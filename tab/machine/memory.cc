// Memory and disks, whose pieces come when they are first touched.
#include <algorithm>
#include <cstdlib>
#include <cstring>

#include "board.h"

namespace ferry {

Ram ram;
Changes changes;
std::vector<std::pair<std::string, std::unique_ptr<Part>>> disks;
void (*page_alone)(u32 part, u32 page, u8 *into);

/// Memory above 3 GiB continues at 4 GiB, as virtax lays it out.
constexpr u64 LOW_END = 0xc0000000, HIGH = 1ull << 32;

Part::Part(u32 number, u64 size, u8 *whole) : number_(number), size_(size), whole_(whole) {
  u32 count = u32((size + PIECE - 1) / PIECE);
  missing_.resize(count + 1);
  if (!whole) pieces_.resize(count);
}

void Part::miss(u32 piece) {
  if (piece < missing_.size()) missing_[piece] = 0xffff;
}

u8 *Part::place(u32 piece, bool makes) {
  if (whole_) return whole_ + u64(piece) * PIECE;
  if (!pieces_[piece] && makes) {
    pieces_[piece] = static_cast<u8 *>(calloc(1, PIECE));
    if (!pieces_[piece]) host_failed("this tab has no more memory for the machine's disk");
  }
  return pieces_[piece];
}

bool Part::give(u32 page, const u8 *bytes) {
  u32 piece = page / 16;
  u16 bit = u16(1 << page % 16);
  if (piece >= missing_.size() || !(missing_[piece] & bit)) return false;
  memcpy(place(piece, true) + page % 16 * PAGE, bytes, PAGE);
  missing_[piece] &= u16(~bit);
  return true;
}

/// Brings a page that is missing, and with it what else is missing of its piece.
void Part::bring(u32 page) {
  u32 piece = page / 16;
  u8 *into = place(piece, true);
  if (page_alone) {
    page_alone(number_, page, into + page % 16 * PAGE);
    missing_[piece] &= u16(~(1 << page % 16));
    return;
  }
  if (missing_[piece] == 0xffff) {
    host_piece(number_, piece, into);
  } else {
    // Some of its pages are here, and the machine may have written to them since.
    static u8 bytes[PIECE];
    host_piece(number_, piece, bytes);
    for (u32 i = 0; i < 16; i++)
      if (missing_[piece] >> i & 1) memcpy(into + i * PAGE, bytes + i * PAGE, PAGE);
  }
  missing_[piece] = 0;
  // That may have taken long: whoever runs the machine gets a turn before it goes on.
  leave();
}

void Part::read(u64 at, u8 *into, u64 size) {
  while (size) {
    u32 from = u32(at % PAGE), part = u32(std::min<u64>(size, PAGE - from)), page = u32(at / PAGE);
    const u8 *held = nullptr;
    if (at < size_) {
      if (missing_[page / 16] >> (page % 16) & 1) bring(page);
      held = place(page / 16, false);
    }
    if (held) memcpy(into, held + at % PIECE, part);
    else memset(into, 0, part);
    at += part, into += part, size -= part;
  }
}

void Part::write(u64 at, const u8 *from, u64 size) {
  while (size && at < size_) {
    if (changes.on()) changes.disk(number_ - 2, u32(at / PAGE));
    u32 begin = u32(at % PAGE), part = u32(std::min<u64>(size, PAGE - begin)), page = u32(at / PAGE);
    u16 bit = u16(1 << page % 16);
    if (missing_[page / 16] & bit) {
      // A page that is written whole need not come first.
      if (part == PAGE) missing_[page / 16] &= u16(~bit);
      else bring(page);
    }
    memcpy(place(page / 16, true) + at % PIECE, from, part);
    at += part, from += part, size -= part;
  }
}

u8 *Ram::page(u64 address, bool writes) {
  u64 at = address;
  if (at >= HIGH) at = at - HIGH + LOW_END;
  else if (at >= LOW_END) at = ~0ull;
  if (at < memory->size()) {
    u8 *held = memory->here(at & ~4095ull);
    if (writes && changes.on()) changes.memory(u32(at / PAGE), held);
    return held;
  }
  if (!writes && assets && address >= assets_at && address - assets_at < assets->size() - assets_from)
    return assets->here(((address - assets_at) & ~4095ull) + assets_from);
  return nullptr;
}

void Ram::read(u64 address, void *into, u32 size) {
  u8 *to = static_cast<u8 *>(into);
  while (size) {
    u32 from = u32(address & 4095), part = std::min(size, 4096 - from);
    if (const u8 *held = page(address, false)) memcpy(to, held + from, part);
    else memset(to, 0, part);
    address += part, to += part, size -= part;
  }
}

void Ram::write(u64 address, const void *from, u32 size) {
  const u8 *of = static_cast<const u8 *>(from);
  while (size) {
    u32 begin = u32(address & 4095), part = std::min(size, 4096 - begin);
    if (u8 *held = page(address, true)) {
      memcpy(held + begin, of, part);
      code_changed(address, part);
    }
    address += part, of += part, size -= part;
  }
}

void Changes::begin(const State &came) {
  on_ = true;
  // With the twelve bytes of its head.
  state_.assign(came.raw.at - 12, came.raw.at + came.raw.size);
  state_.resize((state_.size() + PAGE - 1) / PAGE * PAGE);
  noted_.assign(ram.memory->size() / PAGE, false);
  processors_ask_again();
}

void Changes::note(u32 page, const u8 *holds) {
  noted_[page] = true;
  pages_.push_back(page);
  before_.insert(before_.end(), holds, holds + PAGE);
}

void Changes::disk(u32 disk, u32 block) { blocks_[{disk, block}] = true; }

namespace {
template <class T> void put(std::vector<u8> &into, T value) {
  into.insert(into.end(), reinterpret_cast<const u8 *>(&value), reinterpret_cast<const u8 *>(&value) + sizeof value);
}

/// Writes the stretches of 8 bytes in which `now` is not as `was`: how many there are, then of each where it begins, how
/// long it is and what it holds. Two that are near each other are one.
void differs(std::vector<u8> &into, const u8 *was, const u8 *now, u32 size) {
  size_t count_at = into.size();
  put<u16>(into, 0);
  u16 count = 0;
  u32 words = size / 8;
  auto same = [&](u32 word) { return !memcmp(was + 8 * word, now + 8 * word, 8); };
  for (u32 at = 0; at < words;) {
    if (same(at)) { at++; continue; }
    u32 end = at + 1;
    for (u32 look = end; look < words && look < end + 2; look++)
      if (!same(look)) end = look + 1;
    put<u16>(into, u16(at)), put<u16>(into, u16(end - at));
    into.insert(into.end(), now + 8 * at, now + 8 * end);
    count++, at = end;
  }
  memcpy(into.data() + count_at, &count, 2);
}
}  // namespace

std::vector<u8> Changes::round(const State &came) {
  std::vector<u8> made;
  size_t count_at = made.size();
  u32 count = 0;
  put<u32>(made, 0);
  for (size_t i = 0; i < pages_.size(); i++) {
    const u8 *was = before_.data() + i * PAGE, *now = ram.memory->here(u64(pages_[i]) * PAGE);
    noted_[pages_[i]] = false;
    if (!memcmp(was, now, PAGE)) continue;
    put<u32>(made, pages_[i]);
    differs(made, was, now, PAGE);
    count++;
  }
  memcpy(made.data() + count_at, &count, 4);
  put<u32>(made, u32(blocks_.size()));
  for (const auto &[where, _] : blocks_) {
    u8 holds[PAGE];
    board_disk(where.first)->read(u64(where.second) * PAGE, holds, PAGE);
    put<u32>(made, where.first), put<u32>(made, where.second);
    made.insert(made.end(), holds, holds + PAGE);
  }
  // The state is told in pieces of a page, each against what was told last.
  std::vector<u8> state = write_state(came);
  put<u32>(made, u32(state.size()));
  std::vector<u8> now = state;
  now.resize((now.size() + PAGE - 1) / PAGE * PAGE), state_.resize(now.size());
  for (size_t at = 0; at < now.size(); at += PAGE) differs(made, state_.data() + at, now.data() + at, PAGE);
  state_ = std::move(now);
  pages_.clear(), before_.clear(), blocks_.clear();
  processors_ask_again();
  return made;
}

u64 Ram::top() const {
  u64 size = memory->size();
  return size > LOW_END ? size - LOW_END + HIGH : size;
}

}  // namespace ferry
