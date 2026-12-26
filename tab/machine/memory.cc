// Memory and disks, whose pieces come when they are first touched.
#include <algorithm>
#include <cstdlib>
#include <cstring>

#include "board.h"

namespace ferry {

Ram ram;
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
  if (at < memory->size()) return memory->here(at & ~4095ull);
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

u64 Ram::top() const {
  u64 size = memory->size();
  return size > LOW_END ? size - LOW_END + HIGH : size;
}

}  // namespace ferry
