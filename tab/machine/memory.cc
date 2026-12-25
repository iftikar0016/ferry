// Memory and disks, whose pieces come when they are first touched.
#include <algorithm>
#include <cstdlib>
#include <cstring>

#include "board.h"

namespace ferry {

Ram ram;
std::vector<std::pair<std::string, std::unique_ptr<Part>>> disks;

/// Memory above 3 GiB continues at 4 GiB, as virtax lays it out.
constexpr u64 LOW_END = 0xc0000000, HIGH = 1ull << 32;

Part::Part(u32 number, u64 size, u8 *whole) : number_(number), size_(size), whole_(whole) {
  u32 count = u32((size + PIECE - 1) / PIECE);
  missing_.resize(count + 1);
  if (!whole) pieces_.resize(count);
}

void Part::miss(u32 piece) {
  if (piece < missing_.size()) missing_[piece] = true;
}

void Part::bring(u32 number) {
  u8 *into = whole_ ? whole_ + u64(number) * PIECE : pieces_[number];
  if (!into) {
    into = pieces_[number] = static_cast<u8 *>(calloc(1, PIECE));
    if (!into) host_failed("this tab has no more memory for the machine's disk");
  }
  host_piece(number_, number, into);
  missing_[number] = false;
  brought_++;
}

u8 *Part::piece(u32 number, bool writes) {
  if (missing_[number]) bring(number);
  if (whole_) return whole_ + u64(number) * PIECE;
  if (!pieces_[number] && writes) {
    pieces_[number] = static_cast<u8 *>(calloc(1, PIECE));
    if (!pieces_[number]) host_failed("this tab has no more memory for the machine's disk");
  }
  return pieces_[number];
}

void Part::read(u64 at, u8 *into, u64 size) {
  while (size) {
    u32 from = u32(at % PIECE), part = u32(std::min<u64>(size, PIECE - from));
    const u8 *held = at < size_ ? piece(u32(at / PIECE), false) : nullptr;
    if (held) memcpy(into, held + from, part);
    else memset(into, 0, part);
    at += part, into += part, size -= part;
  }
}

void Part::write(u64 at, const u8 *from, u64 size) {
  while (size && at < size_) {
    u32 begin = u32(at % PIECE), part = u32(std::min<u64>(size, PIECE - begin));
    memcpy(piece(u32(at / PIECE), true) + begin, from, part);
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
