// The board on a command line: to test it, to compare it with a real processor, and to learn, before a machine is
// pushed, which of its pieces it needs first.
//
//   machine FOLDER [--seconds N] [--steady] [--type TEXT]... [--needed FILE]
//
// FOLDER holds `state`, `memory`, `assets` and `disk0`, `disk1`, … as whole files.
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
std::vector<std::pair<u32, u32>> needed;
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

}  // namespace

void host_piece(u32 number, u32 piece, u8 *into) {
  if (pread(parts[number].fd, into, PIECE, off_t(piece) * PIECE) < 0) host_failed("a piece cannot be read");
  needed.push_back({number, piece});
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
  double seconds = 1e9;
  std::string typed, list;
  for (int i = 2; i < count; i++) {
    std::string word = words[i], next = i + 1 < count ? words[i + 1] : "";
    if (word == "--seconds") seconds = atof(next.c_str()), i++;
    else if (word == "--steady") steady = true;
    else if (word == "--type") typed += next + "\n", i++;
    else if (word == "--needed") list = next, i++;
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
  board_restore(state);

  double began = host_now(), busy = 0;
  size_t at = 0;
  while (host_now() - began < seconds * 1000 && !powered_off) {
    double since = host_now();
    // Typed as fast as a line takes it, and never faster: the port holds a few bytes.
    for (u32 k = 0; k < 8 && at < typed.size(); k++) serial_typed(u8(typed[at++]));
    double rest = processors_run(20);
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
  if (notes) board_look(), processors_look();
  fprintf(stderr, "\n[%llu million instructions in %.1f s of work: %.0f million a second; %zu pieces, %.1f MiB]\n",
          (unsigned long long)(instructions() / 1000000), busy / 1000, double(instructions()) / 1000 / std::max(busy, 1.0), needed.size(), needed.size() / 16.0);
  if (!list.empty())
    if (FILE *out = fopen(list.c_str(), "w")) {
      for (auto &one : needed) fprintf(out, "%u %u\n", one.first, one.second);
      fclose(out);
    }
}
