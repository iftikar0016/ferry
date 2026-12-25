// The board for `ferry push`: it runs a copy of the machine for a moment while ferry holds it, as a tab would, to learn
// which pages the machine needs first. ferry starts this program and talks to it over the socket at its standard input,
// in frames: four numbers of 32 bits (what, two more by what it is, the size) and so many bytes. Its one argument is the
// pace of the machine's clock.
#include <poll.h>
#include <sys/mman.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <unistd.h>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <deque>
#include <memory>
#include <string>
#include <vector>

#include "board.h"

using namespace ferry;

namespace {

/// What ferry says.
enum : u32 { STATE = 1, PART, MISSING, START, PIECE_HERE, CONNECT, SEND, CLOSE, END, MARK };
/// What it is told: a piece is wanted, something came on a connection, these pages were touched, it cannot go on, and how
/// many pages were touched when it asked.
enum : u32 { WANTED = 1, STREAM, TOUCHED, FAILED, MARKED };

struct Frame {
  u32 what = 0, a = 0, b = 0, size = 0;
  std::vector<u8> bytes;
};

std::deque<Frame> waiting;
/// How much faster the machine's clock goes than this computer's. Seen from inside, a clock that goes twice as fast is a
/// processor half as fast, and a machine does things in another order then.
double pace = 1;
std::vector<u32> touched;
/// The piece that came last: its pages are touched one after another.
u32 last_part = ~0u, last_piece = ~0u;
u8 last[PIECE];

void all(bool in, void *at, size_t size) {
  for (u8 *bytes = static_cast<u8 *>(at); size;) {
    ssize_t some = in ? read(0, bytes, size) : write(0, bytes, size);
    if (some <= 0) _exit(1);  // ferry is gone
    bytes += some, size -= size_t(some);
  }
}
Frame heard() {
  Frame frame;
  all(true, &frame, 16);
  frame.bytes.resize(frame.size);
  all(true, frame.bytes.data(), frame.size);
  return frame;
}
void say(u32 what, u32 a, u32 b, const void *bytes, u32 size) {
  u32 head[4] = {what, a, b, size};
  all(false, head, sizeof head);
  all(false, const_cast<void *>(bytes), size);
}

void one_page(u32 part, u32 page, u8 *into) {
  touched.push_back(part), touched.push_back(page);
  if (part != last_part || page / 16 != last_piece) {
    host_piece(part, page / 16, last);
    last_part = part, last_piece = page / 16;
  }
  memcpy(into, last + page % 16 * PAGE, PAGE);
}

u8 *room(u64 size) {
  void *at = mmap(nullptr, size + PIECE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON | MAP_NORESERVE, -1, 0);
  if (at == MAP_FAILED) host_failed("there is no memory for it");
  return static_cast<u8 *>(at);
}

}  // namespace

void host_piece(u32 part, u32 piece, u8 *into) {
  say(WANTED, part, piece, nullptr, 0);
  while (true) {
    Frame frame = heard();
    if (frame.what != PIECE_HERE) {
      waiting.push_back(std::move(frame));
      continue;
    }
    memset(into, 0, PIECE);
    memcpy(into, frame.bytes.data(), std::min<size_t>(frame.bytes.size(), PIECE));
    return;
  }
}
double host_now() {
  return pace * std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now().time_since_epoch()).count();
}
double host_time() { return double(time(nullptr)) * 1000; }
void host_said(const u8 *, u32) {}
void host_frame(const u8 *, u32) {}
void host_stream(u32 port, u32 what, const u8 *bytes, u32 size) { say(STREAM, port, what, bytes, size); }
void host_note(const char *) {}
void host_failed(const char *words) {
  say(FAILED, 0, 0, words, u32(strlen(words)));
  _exit(1);
}
void host_random(u8 *into, u32 size) { if (getentropy(into, size)) abort(); }

int main(int count, char **words) {
  if (count > 1) pace = std::max(0.1, atof(words[1]));
  std::vector<u8> saved;
  std::vector<std::unique_ptr<Part>> parts;
  std::vector<std::string> names;
  State state;
  bool runs = false;
  double rest = 0;
  page_alone = one_page;
  while (true) {
    pollfd in{0, POLLIN, 0};
    while (!waiting.empty() || !runs || poll(&in, 1, rest > 0 ? int(rest) + 1 : 0) > 0) {
      Frame frame;
      if (waiting.empty()) frame = heard();
      else frame = std::move(waiting.front()), waiting.pop_front();
      rest = 0;
      const u8 *bytes = frame.bytes.data();
      switch (frame.what) {
        case STATE: saved = std::move(frame.bytes); break;
        case PART: {
          u64 size = u64(frame.b) << 32 | frame.a;
          u32 number = u32(parts.size());
          parts.push_back(std::make_unique<Part>(number, size, number < 2 && size ? room(size) : nullptr));
          names.emplace_back(reinterpret_cast<const char *>(bytes), frame.size);
          break;
        }
        case MISSING:
          for (u32 i = 0; i + 4 <= frame.size; i += 4) {
            u32 piece;
            memcpy(&piece, bytes + i, 4);
            parts[frame.a]->miss(piece);
          }
          break;
        case START:
          if (!read_state({saved.data(), saved.size()}, state)) host_failed("its state cannot be read");
          ram.memory = std::move(parts[0]);
          if (parts[1]->size()) ram.assets = std::move(parts[1]);
          for (size_t i = 2; i < parts.size(); i++) disks.emplace_back(names[i], std::move(parts[i]));
          processors_restore(state);
          board_restore(state);
          runs = true;
          break;
        case CONNECT: stream_open(frame.a, frame.b); break;
        case SEND: stream_send(frame.a, bytes, frame.size); break;
        case CLOSE: stream_close(frame.a); break;
        case MARK: say(MARKED, u32(touched.size() / 2), 0, nullptr, 0); break;
        case END:
          say(TOUCHED, 0, 0, touched.data(), u32(touched.size() * 4));
          return 0;
      }
    }
    rest = powered_off ? 1000 : std::max(0.0, processors_run(5 * pace)) / pace;
  }
}
