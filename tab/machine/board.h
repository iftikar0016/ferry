// The board: everything of virtax's virtual computer that is not a processor.
#pragma once
#include <map>
#include <memory>

#include "host.h"
#include "state.h"

namespace ferry {

/// The size of the pieces a machine is brought in, and of the pages they are made of.
constexpr u32 PIECE = 65536, PAGE = 4096;

/// A part of the machine, such as a disk, whose pieces are brought when they are first touched. A piece nobody marked
/// as missing holds zeros.
///
/// Single pages can be here before their piece is: the ones a machine needs first come together, ahead of all else.
class Part {
 public:
  Part(u32 number, u64 size, u8 *whole);
  void miss(u32 piece);
  /// Puts one page here, unless it is here already.
  bool give(u32 page, const u8 *bytes);
  void read(u64 at, u8 *into, u64 size);
  void write(u64 at, const u8 *from, u64 size);
  u64 size() const { return size_; }
  u32 number() const { return number_; }
  /// Whether this page has come.
  bool has(u32 page) const { return !(missing_[page / 16] >> (page % 16) & 1); }
  /// For memory: `at` without the check, once its page is here.
  u8 *here(u64 at) {
    u32 page = u32(at / PAGE);
    if (missing_[page / 16] >> (page % 16) & 1) bring(page);
    return whole_ + at;
  }

 private:
  void bring(u32 page);
  /// Where a piece is, or null when it holds zeros and `makes` is false.
  u8 *place(u32 piece, bool makes);
  u32 number_;
  u64 size_;
  u8 *whole_;
  std::vector<u8 *> pieces_;
  /// For each piece, which of its sixteen pages are not here.
  std::vector<u16> missing_;
};

/// Set to be told of every single page when it is first touched, and to be asked for that page alone: this is how
/// `ferry push` learns what a machine needs first.
extern void (*page_alone)(u32 part, u32 page, u8 *into);

/// What the machine has changed since this was asked last, for the server it came from, which goes on from there should this
/// tab end. Of a page of memory only the words that differ are told, so what stood there before is kept until then.
class Changes {
 public:
  /// Begins with a machine that came as `came`, which is what the server has of it. Until then nothing is noted.
  void begin(const State &came);
  bool on() const { return on_; }
  /// This page of memory is about to be written, or this block of a disk was.
  void memory(u32 page, const u8 *holds) {
    if (page < noted_.size() && !noted_[page]) note(page, holds);
  }
  void disk(u32 disk, u32 block);
  /// Whether there is anything to tell but the state.
  bool any() const { return !pages_.empty() || !blocks_.empty(); }
  /// One round, for `unpack` in crates/visit: everything that has changed, and the state the machine is in now.
  std::vector<u8> round(const State &came);

 private:
  void note(u32 page, const u8 *holds);
  bool on_ = false;
  std::vector<bool> noted_;
  std::vector<u32> pages_;
  /// The pages as they were, one after another.
  std::vector<u8> before_;
  std::map<std::pair<u32, u32>, bool> blocks_;
  std::vector<u8> state_;
};
extern Changes changes;

/// The machine's memory, and the read-only files virtax shows it above it.
struct Ram {
  std::unique_ptr<Part> memory, assets;
  /// Where the machine sees the assets, and where in their file what it sees begins.
  u64 assets_at = 0, assets_from = 0;

  /// Where the page at a guest address is, or null when there is no memory. `writes` says what it is wanted for.
  u8 *page(u64 address, bool writes);
  void read(u64 address, void *into, u32 size);
  void write(u64 address, const void *from, u32 size);
  template <class T> T get(u64 address) {
    T value{};
    read(address, &value, sizeof value);
    return value;
  }
  template <class T> void put(u64 address, T value) { write(address, &value, sizeof value); }
  /// The guest address just past the last memory.
  u64 top() const;
};
extern Ram ram;

/// The disks, by the names the machine has for them, such as `boot`. One without a name is any that is left.
extern std::vector<std::pair<std::string, std::unique_ptr<Part>>> disks;

/// Time inside: ticks of the machine's own clock, which counts `khz` a millisecond.
struct Clock {
  double khz = 1e6;
  /// Follows the host's clock, or counts only what the machine does, so that every run is the same.
  bool follows = true;
  /// How many milliseconds the machine was held still before it came. Its time has not stood still meanwhile.
  double held = 0;
  /// How many ticks one instruction takes when it does not follow the host's.
  double each = 10;
};
extern Clock machine_clock;

/// Memory at this guest address was written by something other than the processor, which may have run it as code.
void code_changed(u64 address, u32 size);

/// The disk that came as this one of them, wherever it is now.
Part *board_disk(u32 number);
/// Sets the devices up as they were saved.
void board_restore(const State &state);
/// The devices as virtax saves them, in the machine's state `into`, which came as `came`.
void board_save(const State &came, Message &into);
/// Reads or writes a device at a guest address where there is no memory.
u64 board_read(u64 address, u32 size);
void board_write(u64 address, u64 value, u32 size);
u32 port_read(u16 port, u32 size);
void port_write(u16 port, u32 value, u32 size);
/// A level interrupt was finished by the processor.
void ioapic_finished(u8 vector);
/// Says what the devices and the processors are at, to find out why nothing happens.
void board_look();
void processors_look();
/// Called before each slice the machine runs.
void board_goes_on();
/// Someone typed.
void serial_typed(u8 byte);
/// A frame came for the machine.
void net_arrived(const u8 *bytes, u32 size);
/// The same with virtio's head of twelve bytes before it.
void net_arrived_whole(const u8 *bytes, u32 size);
/// Connections into the machine over its vsock, as virtax itself makes them to the init inside. Each has a port of the
/// host's for its name; what becomes of it is told to `host_stream`.
void stream_open(u32 port, u32 to);
void stream_send(u32 port, const u8 *bytes, u32 size);
void stream_close(u32 port);
/// Sends an interrupt message to the processors.
void message(u32 low, u32 high, u32 data);

/// From now on the processors ask for a page again before they write to it.
void processors_ask_again();
/// Makes the processors and gives them their state.
void processors_restore(const State &state);
/// The processors as virtax saves them, and the machine's clock, which has gone on with them.
void processors_save(const State &came, Message &into);
std::vector<u8> clock_save(const State &came);
/// Runs until about `milliseconds` have gone by, or nothing is left to do. Says how long nothing is to be done.
double processors_run(double milliseconds);
/// Interrupts every processor as virtax does when a machine comes back.
void processors_nmi();
u64 instructions();
/// Ends the run under way.
void leave();

/// Whether the machine has switched itself off, and whether it wants to start anew then.
extern bool powered_off, starts_anew;

}  // namespace ferry
