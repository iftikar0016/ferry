// The board on a command line, to test it and to compare it with a real processor.
//
//   machine FOLDER [--seconds N] [--steady] [--type TEXT]... [--out FILE] [--rounds MILLISECONDS]
//
// FOLDER holds `state`, `memory`, `assets` and `disk0`, `disk1`, … as whole files. The state it has at the end goes into FILE.
// With --rounds it tells its changes as often as that, as a tab does, and a copy that is kept by them alone has to be the same
// at the end, byte for byte.
#include <fcntl.h>
#include <poll.h>
#include <sys/mman.h>
#include <sys/random.h>
#include <sys/stat.h>
#include <unistd.h>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <memory>
#include <string>
#include <vector>

#include "board.h"

using namespace ferry;

namespace {

struct File {
  int fd = -1;
  u64 size = 0;
};
std::vector<File> parts;
size_t brought;
bool steady, notes = getenv("NOTES");
double frozen = 1.8e12;

File opened(const std::string &path) {
  File file;
  file.fd = open(path.c_str(), O_RDONLY);
  struct stat found {};
  if (file.fd >= 0 && !fstat(file.fd, &found)) file.size = u64(found.st_size);
  return file;
}

std::unique_ptr<Part> part(u32 number, u8 *whole) {
  u64 size = parts[number].size;
  auto made = std::make_unique<Part>(number, size, whole);
  for (u32 i = 0; i < (size + PIECE - 1) / PIECE; i++) made->miss(i);
  return made;
}

u8 *room(u64 size) {
  void *at = mmap(nullptr, size + PIECE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON | MAP_NORESERVE, -1, 0);
  if (at == MAP_FAILED) host_failed("no memory");
  return static_cast<u8 *>(at);
}

/// The machine as the server has it that is told of its changes: its memory, disks and state.
struct Copy {
  std::vector<u8 *> parts;
  std::vector<u64> sizes;
  std::vector<u8> state;
  u32 count = 0;
  u64 told = 0, most = 0;

  explicit Copy(const std::string &folder) {
    for (u32 i = 0;; i++) {
      File file = opened(folder + (i ? "/disk" + std::to_string(i - 1) : "/memory"));
      if (file.fd < 0) break;
      void *at = mmap(nullptr, file.size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_NORESERVE, file.fd, 0);
      if (at == MAP_FAILED) host_failed("no memory for the copy");
      parts.push_back(static_cast<u8 *>(at)), sizes.push_back(file.size);
    }
    File came = opened(folder + "/state");
    state.resize(came.size);
    if (pread(came.fd, state.data(), state.size(), 0) != ssize_t(state.size())) host_failed("there is no state");
  }
  void lay(const std::vector<u8> &round) {
    size_t at = 0;
    auto number = [&]<class T>(T) { T value; memcpy(&value, &round.at(at + sizeof(T) - 1) - (sizeof(T) - 1), sizeof(T)); at += sizeof(T); return value; };
    auto stretches = [&](u8 *into) {
      for (u16 left = number(u16()); left; left--) {
        u32 from = number(u16()), size = number(u16()) * 8;
        memcpy(into + from * 8, &round.at(at), size), at += size;
      }
    };
    for (u32 left = number(u32()); left; left--) { u32 page = number(u32()); stretches(parts[0] + u64(page) * PAGE); }
    for (u32 left = number(u32()); left; left--) {
      u32 disk = number(u32()), block = number(u32());
      memcpy(parts[1 + disk] + u64(block) * PAGE, &round.at(at), PAGE), at += PAGE;
    }
    u32 size = number(u32());
    state.resize((size + PAGE - 1) / PAGE * PAGE);
    for (size_t i = 0; i < state.size(); i += PAGE) stretches(state.data() + i);
    state.resize(size);
    if (at != round.size()) host_failed("a round holds more than it says");
    count++, told += round.size(), most = std::max<u64>(most, round.size());
  }
  bool is_same(const State &came) {
    u64 wrong = 0;
    std::vector<u8> own(PIECE);
    for (u32 part = 0; part < parts.size(); part++) {
      Part &here = part ? *board_disk(part - 1) : *ram.memory;
      for (u64 page = 0; page < sizes[part] / PAGE; page++) {
        if (!here.has(u32(page))) continue;
        here.read(page * PAGE, own.data(), PAGE);
        if (memcmp(own.data(), parts[part] + page * PAGE, PAGE)) wrong++, fprintf(stderr, wrong < 9 ? "[part %u page %llu is not the same]\n" : "", part, (unsigned long long)page);
      }
    }
    if (state != write_state(came)) wrong++, fprintf(stderr, "[the state is not the same]\n");
    fprintf(stderr, "[%u rounds, %.1f MiB, the largest %.2f MiB; the copy is %s]\n", count, double(told) / (1 << 20), double(most) / (1 << 20), wrong ? "NOT THE SAME" : "the same");
    return !wrong;
  }
};

}  // namespace

void host_piece(u32 number, u32 piece, u8 *into) {
  if (pread(parts[number].fd, into, PIECE, off_t(piece) * PIECE) < 0) host_failed("a piece cannot be read");
  brought++;
}
double host_now() {
  return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now().time_since_epoch()).count();
}
double host_time() { return steady ? frozen : double(time(nullptr)) * 1000; }
void host_said(const u8 *bytes, u32 size) { fwrite(bytes, 1, size, stdout); fflush(stdout); }
void host_frame(const u8 *, u32) {}
void host_stream(u32, u32, const u8 *, u32) {}
void host_note(const char *words) { if (notes) fprintf(stderr, "[%s]\n", words); }
void host_failed(const char *words) { fprintf(stderr, "\n[the machine cannot go on: %s]\n", words); exit(1); }
void host_random(u8 *into, u32 size) { if (getentropy(into, size)) abort(); }

int main(int count, char **words) {
  double seconds = 1e9, rounds = 0;
  std::string typed, out;
  for (int i = 2; i < count; i++) {
    std::string word = words[i], next = i + 1 < count ? words[i + 1] : "";
    if (word == "--seconds") seconds = atof(next.c_str()), i++;
    else if (word == "--steady") steady = true;
    else if (word == "--type") typed += next + "\n", i++;
    else if (word == "--out") out = next, i++;
    else if (word == "--rounds") rounds = atof(next.c_str()), i++;
  }
  if (count < 2) return 2;
  std::string folder = words[1];
  machine_clock.follows = !steady;

  File saved = opened(folder + "/state");
  std::vector<u8> bytes(saved.size);
  if (!saved.size || pread(saved.fd, bytes.data(), bytes.size(), 0) != ssize_t(bytes.size())) host_failed("there is no state");
  State state;
  if (!read_state({bytes.data(), bytes.size()}, state)) host_failed("the state is damaged");
  parts = {opened(folder + "/memory"), opened(folder + "/assets")};
  ram.memory = part(0, room(parts[0].size));
  if (parts[1].size) ram.assets = part(1, room(parts[1].size));
  for (u32 i = 0;; i++) {
    File disk = opened(folder + "/disk" + std::to_string(i));
    if (disk.fd < 0) break;
    parts.push_back(disk);
    disks.emplace_back("", part(u32(parts.size() - 1), nullptr));
  }
  processors_restore(state);
  // Before the devices, which answer at once what was asked of them before.
  if (rounds > 0) changes.begin(state);
  board_restore(state);

  std::unique_ptr<Copy> copy;
  if (rounds > 0) copy = std::make_unique<Copy>(folder), copy->lay(changes.round(state));

  double began = host_now(), busy = 0, told = began;
  size_t at = 0;
  while (host_now() - began < seconds * 1000 && !powered_off) {
    double since = host_now();
    // Typed as fast as a line takes it, and never faster: the port holds a few bytes.
    for (u32 k = 0; k < 8 && at < typed.size(); k++) serial_typed(u8(typed[at++]));
    double rest = processors_run(copy ? std::min(20.0, rounds) : 20);
    if (copy && host_now() - told >= rounds) copy->lay(changes.round(state)), told = host_now();
    busy += host_now() - since;
    if (rest < 0) break;
    pollfd in{0, POLLIN, 0};
    if (typed.empty() && isatty(0) + 1 && poll(&in, 1, int(rest)) > 0) {
      u8 keys[64];
      ssize_t got = read(0, keys, sizeof keys);
      for (ssize_t k = 0; k < got; k++) serial_typed(keys[k]);
      if (got == 0) usleep(u32(rest * 1000));
    } else if (!typed.empty() && rest > 0 && at == typed.size()) {
      usleep(u32(std::min(rest, 50.0) * 1000));
    }
  }
  bool same = !copy || (copy->lay(changes.round(state)), copy->is_same(state));
  if (notes) board_look(), processors_look();
  if (!out.empty()) {
    std::vector<u8> made = write_state(state);
    FILE *file = fopen(out.c_str(), "wb");
    if (!file || fwrite(made.data(), 1, made.size(), file) != made.size() || fclose(file)) host_failed("the state is not written");
  }
  fprintf(stderr, "\n[%llu million instructions in %.1f s of work: %.0f million a second; %zu pieces, %.1f MiB]\n",
          (unsigned long long)(instructions() / 1000000), busy / 1000, double(instructions()) / 1000 / std::max(busy, 1.0), brought, double(brought) / 16);
  return same ? 0 : 1;
}
