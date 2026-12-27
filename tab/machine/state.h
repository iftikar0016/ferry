// What virtax saves of a machine beside its memory, as the board reads it.
#pragma once
#include <cstdint>
#include <string>
#include <vector>

namespace ferry {

typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;
typedef unsigned long long u64;  // as Bochs has it everywhere, and not a long

struct Bytes {
  const u8 *at = nullptr;
  size_t size = 0;

  /// The number of `T` at `from`, or 0 past the end.
  template <class T> T get(size_t from) const {
    T value{};
    if (from + sizeof(T) <= size) __builtin_memcpy(&value, at + from, sizeof(T));
    return value;
  }
};

struct Msr {
  u32 index;
  u64 data;
};

struct Leaf {
  u32 function, index, flags, eax, ebx, ecx, edx;
};

struct Processor {
  /// The whole message, as it came.
  Bytes raw;
  std::vector<Leaf> cpuid;
  Bytes mp_state, regs, sregs, xsave, xcrs, debug, lapic, events;
  std::vector<Msr> msrs;
  u32 tsc_khz = 0;

  u64 msr(u32 index, u64 otherwise = 0) const;
};

enum Kind { BLOCK, NET, VSOCK, ASSETS, MEMORY, BALLOON };

struct Queue {
  u32 size = 0, vector = 0xffff;
  bool enabled = false;
  u64 desc = 0, avail = 0, used = 0;
  bool placed = false;
  u16 next_avail = 0, next_used = 0;
};

struct Vector {
  u32 low = 0, high = 0, data = 0, control = 1;
  bool pending = false;
};

struct Device {
  Bytes raw;
  Kind kind = BLOCK;
  std::string name;
  Bytes config, device_config, transport;
  u32 slot = 0;
  u32 device_select = 0, driver_select = 0, config_vector = 0xffff, status = 0, generation = 0, queue_select = 0;
  u64 driver_features = 0;
  std::vector<Queue> queues;
  bool enabled = false, masked = false;
  std::vector<Vector> vectors;
};

struct State {
  Bytes raw;
  u64 memory = 0;
  std::vector<Processor> processors;
  std::vector<Bytes> irqchips;
  /// The kernel's `kvm_clock_data`: the time since the machine's start, as its own clock counts it.
  Bytes clock;
  std::vector<Device> devices;
  // The serial port.
  u32 divisor_low = 0, divisor_high = 0, interrupt_enable = 0, line_control = 0, modem_control = 0, scratch = 0;
  std::vector<u8> serial_in;
  u32 clock_index = 0, pci_address = 0;
};

/// Reads a state as virtax saved it. It keeps pointing into `bytes`. False when they are none.
bool read_state(Bytes bytes, State &state);

/// One message of such a state while it is written anew: the fields nobody sets stay as they came, also those ferry does
/// not know of.
class Message {
 public:
  Message() = default;
  explicit Message(Bytes from);
  /// Sets a field in place of all there were of its number. Like virtax, it leaves out numbers that are 0 and bytes that
  /// are none.
  Message &number(u32 field, u64 value);
  Message &bytes(u32 field, const std::vector<u8> &value);
  /// Sets a message, or a list of them. An empty one is written too.
  Message &message(u32 field, const std::vector<u8> &value) { return messages(field, {value}); }
  Message &messages(u32 field, const std::vector<std::vector<u8>> &values);
  std::vector<u8> done() const;

 private:
  void drop(u32 field);
  std::vector<std::pair<u32, std::vector<u8>>> fields_;
};

/// The state as virtax would save it now, made from the state the machine came with and what has become of it.
std::vector<u8> write_state(const State &came);

}  // namespace ferry
