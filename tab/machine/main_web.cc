// The board in a browser: what the page's worker calls.
//
// The worker first asks for room for the state and copies it in, then says how large each part is and which of its
// pieces are missing here, and starts the machine. From then on it lets the machine run for a few milliseconds at a
// time, and hands it what was typed in between.
#include <emscripten.h>

#include <cstdlib>
#include <cstring>
#include <memory>
#include <vector>

#include "board.h"

using namespace ferry;

namespace {
std::vector<u8> saved;
std::vector<std::unique_ptr<Part>> parts;
/// The same parts, wherever they have gone once the machine runs.
std::vector<Part *> every;
std::vector<std::string> names;
State state;
std::vector<u8> told;
bool visits = false;
}  // namespace

extern "C" {
bool ferry_start();

/// Room for the saved state.
EMSCRIPTEN_KEEPALIVE u8 *ferry_state(u32 size) {
  saved.resize(size);
  return saved.data();
}

/// The next part of the machine: its memory, its assets, then its disks, each by the name the machine has for it, as so
/// many bytes in `name`. Memory and assets lie in one piece. Answers false when the tab has no room for it.
EMSCRIPTEN_KEEPALIVE bool ferry_part(double size, const char *name, u32 length) {
  u32 number = u32(parts.size());
  u8 *whole = nullptr;
  if (number < 2 && size > 0) {
    // Untouched pages of a fresh allocation are zeros and take no room yet.
    whole = static_cast<u8 *>(calloc(1, size_t(size) + PIECE));
    if (!whole) return false;
    whole = reinterpret_cast<u8 *>((reinterpret_cast<uintptr_t>(whole) + 4095) & ~uintptr_t(4095));
  }
  parts.push_back(std::make_unique<Part>(number, u64(size), whole));
  every.push_back(parts.back().get());
  names.emplace_back(name, length);
  return true;
}

/// Lays a page of memory before the machine starts: `bytes` say what is not as it was, bit by bit. At first all of it is
/// zeros. Without bytes it is zeros again.
EMSCRIPTEN_KEEPALIVE void ferry_lay(u32 page, const u8 *bytes) {
  u8 *at = every[0]->here(u64(page) * PAGE);
  if (bytes) for (u32 i = 0; i < PAGE; i++) at[i] ^= bytes[i];
  else memset(at, 0, PAGE);
}

EMSCRIPTEN_KEEPALIVE void ferry_missing(u32 part, u32 piece) { parts[part]->miss(piece); }

/// A page that came ahead of its piece, before the machine started or after. Answers whether it was still missing.
EMSCRIPTEN_KEEPALIVE bool ferry_give(u32 part, u32 page, const u8 *bytes) { return every[part]->give(page, bytes); }

/// Follows the host's clock, or counts instructions alone, so that every run is the same.
EMSCRIPTEN_KEEPALIVE void ferry_steady() { machine_clock.follows = false; }

/// Starts a machine that is on a visit: it has gone on in no other place, and was held still for so many milliseconds. From
/// here on its changes are noted for `ferry_round`.
EMSCRIPTEN_KEEPALIVE bool ferry_visit(double held) {
  machine_clock.held = held;
  visits = true;
  return ferry_start();
}

/// Everything that has changed since the last round, and the state the machine is in. How long that is, `ferry_told` says.
EMSCRIPTEN_KEEPALIVE const u8 *ferry_round() {
  told = changes.round(state);
  return told.data();
}
EMSCRIPTEN_KEEPALIVE u32 ferry_told() { return u32(told.size()); }
/// Once it is switched off: whether it wants to start anew.
EMSCRIPTEN_KEEPALIVE bool ferry_anew() { return starts_anew; }
/// Whether anything but the processor has changed since.
EMSCRIPTEN_KEEPALIVE bool ferry_changed() { return changes.any(); }

/// A frame with the head that virtio gives it, for the machine.
EMSCRIPTEN_KEEPALIVE void ferry_frame_whole(const u8 *bytes, u32 size) { net_arrived_whole(bytes, size); }

EMSCRIPTEN_KEEPALIVE bool ferry_start() {
  if (!read_state({saved.data(), saved.size()}, state)) return false;
  ram.memory = std::move(parts[0]);
  if (parts[1]->size()) ram.assets = std::move(parts[1]);
  for (size_t i = 2; i < parts.size(); i++) disks.emplace_back(names[i], std::move(parts[i]));
  processors_restore(state);
  // Before the devices, which answer at once what was asked of them before.
  if (visits) changes.begin(state);
  board_restore(state);
  return true;
}

/// Runs for about so many milliseconds. Answers how many may pass until there is something to do; less than none once
/// the machine is switched off.
EMSCRIPTEN_KEEPALIVE double ferry_run(double milliseconds) { return processors_run(milliseconds); }

EMSCRIPTEN_KEEPALIVE void ferry_typed(u32 byte) { serial_typed(u8(byte)); }

/// A connection into the machine from the host's `port` to its own `to`, and what is said on it.
EMSCRIPTEN_KEEPALIVE void ferry_connect(u32 port, u32 to) { stream_open(port, to); }
EMSCRIPTEN_KEEPALIVE void ferry_send(u32 port, const u8 *bytes, u32 size) { stream_send(port, bytes, size); }
EMSCRIPTEN_KEEPALIVE void ferry_close(u32 port) { stream_close(port); }

/// Room for bytes the worker hands over.
EMSCRIPTEN_KEEPALIVE u8 *ferry_room(u32 size) { return static_cast<u8 *>(malloc(size)); }
EMSCRIPTEN_KEEPALIVE void ferry_free(u8 *at) { free(at); }

EMSCRIPTEN_KEEPALIVE void ferry_frame(const u8 *bytes, u32 size) { net_arrived(bytes, size); }

/// How many instructions were run so far.
EMSCRIPTEN_KEEPALIVE double ferry_count() { return double(instructions()); }

EMSCRIPTEN_KEEPALIVE void ferry_look() { board_look(), processors_look(); }
}
