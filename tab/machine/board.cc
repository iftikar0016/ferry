// The devices virtax gives a machine: a serial port, a clock, the power switch, an interrupt controller, and a PCI bus
// with virtio devices on it. They behave as virtax's own do (worker/vmm/src/vm), because the machine's drivers already
// know them and go on where they were.
#include "board.h"

#include <algorithm>
#include <cstdio>
#include <cstring>
#include <deque>
#include <map>

namespace ferry {

bool powered_off = false, starts_anew = false;

namespace {

constexpr u64 ECAM = 0xe0000000, ECAM_SIZE = 1 << 20, IOAPIC = 0xfec00000;
constexpr u32 COMMON_END = 0x38, ISR = 0x1000, DEVICE = 0x2000, NOTIFY = 0x3000, TABLE = 0x4000, PENDING = 0x5000,
              BAR_SIZE = 0x8000;
constexpr u32 SERIAL_PIN = 4;

void note(const char *what, u64 at, u64 value = 0) {
  char words[160];
  snprintf(words, sizeof words, "%s %llx %llx", what, (unsigned long long)at, (unsigned long long)value);
  host_note(words);
}

// --- the interrupt controller ---------------------------------------------------------------------------------------

u64 redirections[24];
u32 ioapic_select, ioapic_id, levels;

void pin_fires(u32 pin) {
  u64 entry = redirections[pin];
  if (entry & (1 << 16)) return;
  // The same words as a message: destination, how it is named, how it is delivered, level or edge.
  u32 low = 0xfee00000 | u32(entry >> 56) << 12 | u32(entry >> 11 & 1) << 2;
  message(low, 0, u32(entry & 0xff) | u32(entry >> 8 & 7) << 8 | u32(entry >> 15 & 1) << 15 | 1 << 14);
  if (entry & (1 << 15)) redirections[pin] |= 1 << 14;
}

void pin(u32 number, bool level) {
  bool was = levels >> number & 1;
  levels = level ? levels | 1u << number : levels & ~(1u << number);
  bool by_level = redirections[number] >> 15 & 1;
  if (level && (by_level ? !(redirections[number] >> 14 & 1) : !was)) pin_fires(number);
}

u32 ioapic_read(u32 offset) {
  if (offset == 0) return ioapic_select;
  if (offset != 0x10) return 0;
  switch (ioapic_select) {
    case 0: case 2: return (ioapic_id & 15) << 24;
    case 1: return 23 << 16 | 0x11;
  }
  u32 index = (ioapic_select - 0x10) >> 1;
  if (index >= 24) return 0;
  return ioapic_select & 1 ? u32(redirections[index] >> 32) : u32(redirections[index]);
}

void ioapic_write(u32 offset, u32 value) {
  if (offset == 0) { ioapic_select = value & 0xff; return; }
  if (offset != 0x10) return;
  if (ioapic_select == 0) { ioapic_id = value >> 24 & 15; return; }
  u32 index = (ioapic_select - 0x10) >> 1;
  if (index >= 24) return;
  u64 &entry = redirections[index];
  if (ioapic_select & 1) entry = u64(value) << 32 | u32(entry);
  else entry = (entry & ~0xffffffffull) | (value & ~u32(1 << 12 | 1 << 14)) | (entry & (1 << 14));
  if ((entry >> 15 & 1) && (levels >> index & 1) && !(entry & (1 << 14))) pin_fires(index);
}

// --- the serial port ------------------------------------------------------------------------------------------------

struct Serial {
  u8 divisor_low, divisor_high, enable, line, modem, scratch;
  std::deque<u8> in;
  bool sent = false;

  void tell() {
    bool wants = ((enable & 1) && !in.empty()) || ((enable & 2) && sent);
    // An edge for each thing there is to say, as a 16550 behind an edge-triggered pin gives.
    pin(SERIAL_PIN, false);
    if (wants) pin(SERIAL_PIN, true);
  }

  u8 read(u32 at) {
    switch (at) {
      case 0: {
        if (line & 0x80) return divisor_low;
        if (in.empty()) return 0;
        u8 byte = in.front();
        in.pop_front();
        tell();
        return byte;
      }
      case 1: return line & 0x80 ? divisor_high : enable;
      case 2:
        if ((enable & 1) && !in.empty()) return 0xc4;
        if ((enable & 2) && sent) { sent = false; pin(SERIAL_PIN, false); return 0xc2; }
        return 0xc1;
      case 3: return line;
      case 4: return modem;
      case 5: return 0x60 | !in.empty();
      case 6: return modem & 0x10 ? u8((modem & 2) << 3 | (modem & 1) << 5 | (modem & 0xc) << 4) : 0xb0;
      default: return scratch;
    }
  }

  void write(u32 at, u8 value) {
    switch (at) {
      case 0:
        if (line & 0x80) { divisor_low = value; return; }
        if (modem & 0x10) { in.push_back(value); tell(); return; }
        host_said(&value, 1);
        sent = true;
        tell();
        return;
      case 1:
        if (line & 0x80) { divisor_high = value; return; }
        if ((value & 2) && !(enable & 2)) sent = true;
        enable = value & 15;
        tell();
        return;
      case 2: if (value & 2) in.clear(); return;
      case 3: line = value; return;
      case 4: modem = value; return;
      case 7: scratch = value; return;
    }
  }
} serial;

// --- the clock on the board -----------------------------------------------------------------------------------------

u8 clock_index;

u8 decimal(u64 value) { return u8(value / 10 << 4 | value % 10); }

u8 clock_read() {
  u64 seconds = u64(host_time() / 1000), of_day = seconds % 86400;
  long long days = (long long)(seconds / 86400), z = days + 719468, era = z / 146097;
  u64 doe = u64(z - era * 146097), yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
  u64 doy = doe - (365 * yoe + yoe / 4 - yoe / 100), mp = (5 * doy + 2) / 153, day = doy - (153 * mp + 2) / 5 + 1;
  u64 month = mp < 10 ? mp + 3 : mp - 9, year = yoe + u64(era) * 400 + (month <= 2);
  switch (clock_index & 0x7f) {
    case 0x00: return decimal(of_day % 60);
    case 0x02: return decimal(of_day / 60 % 60);
    case 0x04: return decimal(of_day / 3600);
    case 0x06: return decimal((days + 4) % 7 + 1);
    case 0x07: return decimal(day);
    case 0x08: return decimal(month);
    case 0x09: return decimal(year % 100);
    case 0x0a: return 0x26;
    case 0x0b: return 0x02;
    case 0x0d: return 0x80;
    case 0x32: return decimal(year / 100);
    default: return 0;
  }
}

// --- the PCI bus and its virtio devices -----------------------------------------------------------------------------

void stream_came(const std::vector<u8> &frame);

struct Virtio {
  Device is;
  std::unique_ptr<Part> own;
  u8 space[4096] = {};
  u32 msix = 0;
  std::deque<std::vector<u8>> frames;
  /// The machine was told that its old connections are gone. When it reads that, it drops every connection it has, without
  /// a word to us. So a new one must not reach it before: what comes for it is held back until the machine gives the
  /// buffer of that message back. `gave` is how many such buffers it had given until then, `had` how many milliseconds it
  /// has had since, and `last` when that was counted.
  bool resets = false;
  u16 gave = 0;
  double had = 0, last = 0;

  u32 word(u32 at) const { u32 v; memcpy(&v, space + at, 4); return v; }
  u64 bar() const { return u64(word(0x14)) << 32 | (word(0x10) & ~15u); }
  bool decodes() const { return space[4] & 2; }
  bool running() const { return (is.status & 4) && !(is.status & 0x40); }
  /// Whether virtax would have its queues at work, and so saves where they stand.
  bool runs_queues() const { return running(); }

  void fire(u32 vector) {
    if (vector >= is.vectors.size()) return;
    Vector &to = is.vectors[vector];
    if (is.enabled && !is.masked && !(to.control & 1)) message(to.low, to.high, to.data);
    else to.pending = true;
  }

  void unmasked() {
    for (u32 i = 0; i < is.vectors.size(); i++)
      if (is.vectors[i].pending && is.enabled && !is.masked && !(is.vectors[i].control & 1)) {
        is.vectors[i].pending = false;
        fire(i);
      }
  }

  void space_write(u32 at, const u8 *from, u32 size) {
    for (u32 i = 0; i < size; i++, at++) {
      if (at == 4) space[4] = from[i] & 0x46;
      else if (at == 5) space[5] = from[i] & 0x05;
      else if (at == 0x11) space[at] = from[i] & 0x80;
      else if (at >= 0x12 && at < 0x18) space[at] = from[i];
      else if (at == 0x3c) space[at] = from[i];
      else if (msix && at == msix + 3) {
        space[at] = (space[at] & 0x3f) | (from[i] & 0xc0);
        is.enabled = space[at] & 0x80, is.masked = space[at] & 0x40;
        unmasked();
      }
    }
  }

  u64 features() const {
    u64 common = 1ull << 32 | 1ull << 29 | 1ull << 28;
    return common | is.driver_features;
  }

  u64 common_read(u32 at) const {
    const Queue none, &q = is.queue_select < is.queues.size() ? is.queues[is.queue_select] : none;
    switch (at) {
      case 0x00: return is.device_select;
      case 0x04: return is.device_select > 1 ? 0 : u32(features() >> (32 * is.device_select));
      case 0x08: return is.driver_select;
      case 0x0c: return is.driver_select > 1 ? 0 : u32(is.driver_features >> (32 * is.driver_select));
      case 0x10: return is.config_vector;
      case 0x12: return is.queues.size();
      case 0x14: return is.status;
      case 0x15: return is.generation;
      case 0x16: case 0x1e: return is.queue_select;
      case 0x18: return q.size;
      case 0x1a: return q.vector;
      case 0x1c: return q.enabled;
      case 0x20: return q.desc;
      case 0x24: return q.desc >> 32;
      case 0x28: return q.avail;
      case 0x2c: return q.avail >> 32;
      case 0x30: return q.used;
      case 0x34: return q.used >> 32;
      default: return 0;
    }
  }

  void common_write(u32 at, u64 value) {
    auto vector = [&](u64 v) { return v < is.vectors.size() ? u32(v) : 0xffffu; };
    Queue none, &q = is.queue_select < is.queues.size() ? is.queues[is.queue_select] : none;
    auto half = [&](u64 &whole, bool high) { whole = high ? u32(whole) | value << 32 : (whole & ~0xffffffffull) | u32(value); };
    switch (at) {
      case 0x00: is.device_select = u32(value); break;
      case 0x08: is.driver_select = u32(value); break;
      case 0x0c: if (is.driver_select < 2) half(is.driver_features, is.driver_select); break;
      case 0x10: is.config_vector = vector(value); break;
      case 0x14:
        if (value == 0) reset();
        else is.status = u32(value) | (is.status & 0x40);
        break;
      case 0x16: is.queue_select = u32(value) & 0xffff; break;
      case 0x18: q.size = u32(value); break;
      case 0x1a: q.vector = vector(value); break;
      case 0x1c: q.enabled = value == 1; q.next_avail = q.next_used = 0; break;
      case 0x20: case 0x24: half(q.desc, at & 4); break;
      case 0x28: case 0x2c: half(q.avail, at & 4); break;
      case 0x30: case 0x34: half(q.used, at & 4); break;
    }
  }

  void reset() {
    is.status = is.queue_select = is.device_select = is.driver_select = 0;
    is.driver_features = 0;
    is.config_vector = 0xffff;
    for (Queue &q : is.queues) q = Queue{q.size ? q.size : 256};
  }

  /// The buffers of one request: where they are, how long, and whether the device writes them.
  struct Buffer { u64 at; u32 size; bool writes; };

  bool next(Queue &q, u16 &head, std::vector<Buffer> &buffers) {
    if (!running() || !q.enabled || !q.size) return false;
    if (ram.get<u16>(q.avail + 2) == q.next_avail) return false;
    head = ram.get<u16>(q.avail + 4 + 2 * (q.next_avail % q.size));
    q.next_avail++;
    buffers.clear();
    u64 table = q.desc;
    u32 index = head, count = q.size;
    for (u32 steps = 0; steps < 4096; steps++) {
      if (index >= count) break;
      u64 at = ram.get<u64>(table + 16 * index);
      u32 size = ram.get<u32>(table + 16 * index + 8);
      u16 flags = ram.get<u16>(table + 16 * index + 12), link = ram.get<u16>(table + 16 * index + 14);
      if (flags & 4) {
        table = at, count = size / 16, index = 0;
        continue;
      }
      buffers.push_back({at, size, bool(flags & 2)});
      if (!(flags & 1)) break;
      index = link;
    }
    return true;
  }

  void done(Queue &q, u16 head, u32 size) {
    u64 entry = q.used + 4 + 8 * (q.next_used % q.size);
    ram.put<u32>(entry, head);
    ram.put<u32>(entry + 4, size);
    ram.put<u16>(q.used + 2, ++q.next_used);
  }

  /// Tells the driver that `count` more requests are done, unless it asked not to be told.
  void tell(Queue &q, u32 count) {
    if (!count) return;
    if (is.driver_features & (1ull << 29)) {
      u16 event = ram.get<u16>(q.avail + 4 + 2 * q.size);
      if (u16(q.next_used - event - 1) >= count) return;
    } else if (ram.get<u16>(q.avail) & 1) return;
    fire(q.vector);
  }

  /// Asks to be told of the very next request.
  void listen(Queue &q) {
    if (is.driver_features & (1ull << 29)) ram.put<u16>(q.used + 4 + 8 * q.size, q.next_avail);
  }

  void kicked(u32 number) {
    if (number >= is.queues.size()) return;
    Queue &q = is.queues[number];
    std::vector<Buffer> buffers;
    u16 head;
    u32 count = 0;
    if (is.kind == NET && number % 2 == 0) { receive(); return; }
    if (is.kind == VSOCK && number == 0) { receive(); return; }
    if (is.kind == VSOCK && number == 2) { receive(); return; }
    std::vector<std::vector<u8>> came;
    do {
      while (next(q, head, buffers)) {
        u32 size = 0;
        if (is.kind == BLOCK) size = block(buffers);
        else if (is.kind == NET) transmit(buffers);
        else if (is.kind == VSOCK) came.push_back(gathered(buffers));
        else if (is.kind == ASSETS) { if (!buffers.empty() && buffers.back().writes) { ram.put<u32>(buffers.back().at, 0); size = 4; } }
        done(q, head, size);
        count++;
      }
      listen(q);
    } while (running() && q.enabled && q.size && ram.get<u16>(q.avail + 2) != q.next_avail);
    tell(q, count);
    for (const std::vector<u8> &one : came) stream_came(one);
  }

  /// Tells the machine that every connection it had is gone, for the host they went to is.
  void connections_gone() {
    if (is.queues.size() < 3) return;
    std::vector<Buffer> buffers;
    u16 head;
    Queue &q = is.queues[2];
    if (!next(q, head, buffers) || buffers.empty()) return;
    ram.put<u32>(buffers[0].at, 0);
    done(q, head, 4);
    resets = true, gave = ram.get<u16>(q.avail + 2), had = 0, last = host_now();
    // It says so when it gives the buffer back.
    if (is.driver_features & (1ull << 29)) ram.put<u16>(q.used + 4 + 8 * q.size, gave);
    tell(q, 1);
  }

  /// Whether what comes for the machine is still held back.
  bool holds() {
    if (resets && ram.get<u16>(is.queues[2].avail + 2) != gave) resets = false;
    return resets;
  }

  u32 block(const std::vector<Buffer> &buffers) {
    if (buffers.size() < 2 || buffers[0].size < 16) return 0;
    u32 kind = ram.get<u32>(buffers[0].at), size = 0;
    u64 at = ram.get<u64>(buffers[0].at + 8) * 512;
    const Buffer &last = buffers.back();
    u8 answer = 0;
    std::vector<u8> bytes;
    for (size_t i = 1; i + 1 < buffers.size(); i++) {
      const Buffer &part = buffers[i];
      bytes.resize(part.size);
      switch (kind) {
        case 0:
          own->read(at, bytes.data(), part.size);
          ram.write(part.at, bytes.data(), part.size);
          at += part.size, size += part.size;
          break;
        case 1:
          ram.read(part.at, bytes.data(), part.size);
          own->write(at, bytes.data(), part.size);
          at += part.size;
          break;
        case 8:
          memset(bytes.data(), 0, part.size);
          ram.write(part.at, bytes.data(), part.size);
          size += part.size;
          break;
        case 11: case 13:
          for (u32 range = 0; range + 16 <= part.size; range += 16) {
            u64 from = ram.get<u64>(part.at + range) * 512, left = u64(ram.get<u32>(part.at + range + 8)) * 512;
            static const u8 zeros[4096] = {};
            for (; left; ) { u32 some = u32(std::min<u64>(left, sizeof zeros)); own->write(from, zeros, some); from += some, left -= some; }
          }
          break;
        case 4: break;
        default: answer = 2;
      }
    }
    ram.put<u8>(last.at + last.size - 1, answer);
    return size + 1;
  }

  std::vector<u8> gathered(const std::vector<Buffer> &buffers) {
    std::vector<u8> frame;
    for (const Buffer &part : buffers) {
      size_t at = frame.size();
      frame.resize(at + part.size);
      ram.read(part.at, frame.data() + at, part.size);
    }
    return frame;
  }

  void transmit(const std::vector<Buffer> &buffers) {
    std::vector<u8> frame = gathered(buffers);
    // With virtio's head: what is left for others to do, such as a checksum or to cut it to size, is written there.
    if (frame.size() > 12) host_frame(frame.data(), u32(frame.size()));
  }

  void receive() {
    if (is.queues.empty() || holds()) return;
    Queue &q = is.queues[0];
    u32 count = 0;
    std::vector<Buffer> buffers;
    u16 head;
    while (!frames.empty() && next(q, head, buffers)) {
      std::vector<u8> &frame = frames.front();
      u32 at = 0;
      for (const Buffer &part : buffers) {
        u32 some = std::min<u32>(part.size, u32(frame.size()) - at);
        ram.write(part.at, frame.data() + at, some);
        at += some;
      }
      done(q, head, at);
      count++;
      frames.pop_front();
    }
    listen(q);
    tell(q, count);
  }

  u64 read(u32 at, u32 size) {
    if (at < COMMON_END) return common_read(at);
    if (at == ISR) return 0;
    if (at >= DEVICE && at < NOTIFY) {
      u64 value = 0;
      for (u32 i = 0; i < size; i++) value |= u64(is.device_config.get<u8>(at - DEVICE + i)) << (8 * i);
      return value;
    }
    if (at >= TABLE && at < PENDING) {
      u32 index = (at - TABLE) / 16, from = (at - TABLE) % 16;
      if (index >= is.vectors.size()) return 0;
      const Vector &v = is.vectors[index];
      u32 words[4] = {v.low, v.high, v.data, v.control};
      u64 value = 0;
      memcpy(&value, reinterpret_cast<u8 *>(words) + from, std::min(size, 16 - from));
      return value;
    }
    if (at >= PENDING) {
      u64 bits = 0;
      for (u32 i = (at - PENDING) * 8; i < is.vectors.size() && i < (at - PENDING) * 8 + 64; i++) bits |= u64(is.vectors[i].pending) << (i % 64);
      return bits;
    }
    return 0;
  }

  void write(u32 at, u64 value, u32 size) {
    if (at < COMMON_END) common_write(at, value);
    else if (at >= NOTIFY && at < TABLE) kicked((at - NOTIFY) / 4);
    else if (at >= TABLE && at < PENDING) {
      u32 index = (at - TABLE) / 16, from = (at - TABLE) % 16;
      if (index >= is.vectors.size() || from % 4 || (size != 4 && size != 8)) return;
      Vector &v = is.vectors[index];
      u32 *words[4] = {&v.low, &v.high, &v.data, &v.control};
      *words[from / 4] = u32(value);
      if (size == 8 && from / 4 + 1 < 4) *words[from / 4 + 1] = u32(value >> 32);
      unmasked();
    }
  }
};

std::vector<std::unique_ptr<Virtio>> devices;
u32 pci_address;

// --- connections into the machine ------------------------------------------------------------------------------------

enum StreamOp : u16 { REQUEST = 1, RESPONSE, RST, SHUTDOWN, RW, CREDIT_UPDATE, CREDIT_REQUEST };

/// The head of every packet on the vsock.
struct Packet {
  u64 from_cid, to_cid;
  u32 from_port, to_port, size;
  u16 kind, op;
  u32 flags, room, taken;
} __attribute__((packed));
static_assert(sizeof(Packet) == 44);

struct Stream {
  u32 to = 0;
  bool stands = false;
  /// How much the machine has room for, how much of ours it took, and how much we sent.
  u32 room = 0, taken = 0, sent = 0, came = 0, told = 0;
  std::deque<u8> waiting;
};
std::map<u32, Stream> streams;
constexpr u32 STREAM_ROOM = 1 << 20;
/// What fits in one of the machine's buffers with the head, whichever kernel it runs.
constexpr u32 STREAM_MOST = 3400;

/// Where a configuration space says how its messages are switched on, or 0.
u32 capability_msix(const std::vector<u8> &space) {
  if (space.size() < 256) return 0;
  for (u32 at = space[0x34], steps = 0; at && steps < 48; at = space[at + 1], steps++)
    if (space[at] == 0x11) return at;
  return 0;
}

Virtio *vsock() {
  for (auto &device : devices)
    if (device->is.kind == VSOCK) return device.get();
  return nullptr;
}

void packet(u32 port, u32 to, u16 op, const u8 *bytes = nullptr, u32 size = 0, u32 flags = 0) {
  Virtio *device = vsock();
  if (!device) return;
  Packet head{2, 3, port, to, size, 1, op, flags, STREAM_ROOM, 0};
  auto found = streams.find(port);
  if (found != streams.end()) head.taken = found->second.told = found->second.came;
  std::vector<u8> frame(sizeof head + size);
  memcpy(frame.data(), &head, sizeof head);
  if (size) memcpy(frame.data() + sizeof head, bytes, size);
  device->frames.push_back(std::move(frame));
  device->receive();
}

/// Sends what waits, as far as the machine has room for it.
void stream_flows(u32 port, Stream &stream) {
  while (stream.stands && !stream.waiting.empty()) {
    u32 free = stream.room - (stream.sent - stream.taken), size = u32(std::min<size_t>({stream.waiting.size(), free, STREAM_MOST}));
    if (!size || free > stream.room) return;
    std::vector<u8> bytes(stream.waiting.begin(), stream.waiting.begin() + size);
    stream.waiting.erase(stream.waiting.begin(), stream.waiting.begin() + size);
    stream.sent += size;
    packet(port, stream.to, RW, bytes.data(), size);
  }
}

void stream_ends(u32 port) {
  if (streams.erase(port)) host_stream(port, 3, nullptr, 0);
}

void stream_came(const std::vector<u8> &frame) {
  if (frame.size() < sizeof(Packet)) return;
  Packet head;
  memcpy(&head, frame.data(), sizeof head);
  u32 port = head.to_port;
  auto found = streams.find(port);
  if (found == streams.end()) {
    if (head.op != RST) packet(port, head.from_port, RST);
    return;
  }
  Stream &stream = found->second;
  stream.room = head.room, stream.taken = head.taken;
  switch (head.op) {
    case RESPONSE:
      stream.stands = true;
      host_stream(port, 1, nullptr, 0);
      break;
    case RW: {
      u32 size = std::min<u32>(head.size, u32(frame.size() - sizeof head));
      stream.came += size;
      host_stream(port, 2, frame.data() + sizeof head, size);
      break;
    }
    case SHUTDOWN:
      if ((head.flags & 3) == 3) packet(port, stream.to, RST), stream_ends(port);
      return;
    case RST: stream_ends(port); return;
    case CREDIT_REQUEST: packet(port, stream.to, CREDIT_UPDATE); break;
  }
  // The stream may be gone by what the host did.
  found = streams.find(port);
  if (found == streams.end()) return;
  if (found->second.came - found->second.told > STREAM_ROOM / 4) packet(port, found->second.to, CREDIT_UPDATE);
  stream_flows(port, found->second);
}

Virtio *in_slot(u32 bus, u32 slot, u32 function) {
  if (bus || function) return nullptr;
  for (auto &device : devices)
    if (device->is.slot == slot) return device.get();
  return nullptr;
}

/// The bridge in slot 0, which only says it is there.
u8 bridge[64];

u64 space_read(u32 bus, u32 slot, u32 function, u32 at, u32 size) {
  const u8 *space = nullptr;
  u32 most = 4096;
  if (Virtio *device = in_slot(bus, slot, function)) space = device->space;
  else if (!bus && !slot && !function) space = bridge, most = sizeof bridge;
  if (!space) return ~0ull;
  u64 value = 0;
  for (u32 i = 0; i < size && at + i < most; i++) value |= u64(space[at + i]) << (8 * i);
  return value;
}

void space_write(u32 bus, u32 slot, u32 function, u32 at, u64 value, u32 size) {
  if (Virtio *device = in_slot(bus, slot, function)) device->space_write(at, reinterpret_cast<u8 *>(&value), size);
}

}  // namespace

Part *board_disk(u32 number) {
  for (auto &device : devices)
    if (device->own && device->own->number() == number + 2) return device->own.get();
  host_failed("there is no such disk");
}

void ioapic_finished(u8 vector) {
  for (u32 i = 0; i < 24; i++) {
    if ((redirections[i] & 0xff) != vector || !(redirections[i] >> 14 & 1)) continue;
    redirections[i] &= ~u64(1 << 14);
    if (levels >> i & 1) pin_fires(i);
  }
}

void board_look() {
  char words[600];
  snprintf(words, sizeof words, "serial: enable %x line %x modem %x sent %d waiting %zu; pin 4 %llx levels %x", serial.enable, serial.line, serial.modem, serial.sent, serial.in.size(), (unsigned long long)redirections[4], levels);
  host_note(words);
  for (auto &device : devices) {
    int at = snprintf(words, sizeof words, "%s: status %x messages %d%d", device->is.name.c_str(), device->is.status, device->is.enabled, device->is.masked);
    if (device->is.kind == VSOCK) at += snprintf(words + at, sizeof words - at, " resets %d gave %u streams %zu", device->resets, device->gave, streams.size());
    for (const Queue &q : device->is.queues)
      if (q.enabled) at += snprintf(words + at, sizeof words - at, "; vector %x took %u of %u gave %u of %u", q.vector, q.next_avail, ram.get<u16>(q.avail + 2), q.next_used, ram.get<u16>(q.used + 2));
    snprintf(words + at, sizeof words - at, "; waiting %zu", device->frames.size());
    host_note(words);
  }
}

void board_goes_on() {
  Virtio *device = vsock();
  if (!device || !device->resets) return;
  // A machine that has not read it after ten seconds never will. Then the connection is worth a try all the same. Where a
  // slice took long, it was a piece of the machine that was waited for, which says nothing about the machine.
  double now = host_now();
  device->had += std::min(now - device->last, 250.0), device->last = now;
  if (device->had > 10000) device->resets = false;
  if (!device->holds()) device->receive();
}

void serial_typed(u8 byte) {
  serial.in.push_back(byte);
  serial.tell();
}

void net_arrived_whole(const u8 *bytes, u32 size) {
  if (size < 12) return;
  for (auto &device : devices) {
    if (device->is.kind != NET || device->frames.size() > 512) continue;
    device->frames.emplace_back(bytes, bytes + size);
    // One buffer for each.
    device->frames.back()[10] = 1, device->frames.back()[11] = 0;
    device->receive();
    return;
  }
}

void net_arrived(const u8 *bytes, u32 size) {
  std::vector<u8> frame(12 + size);
  memcpy(frame.data() + 12, bytes, size);
  net_arrived_whole(frame.data(), u32(frame.size()));
}

void stream_open(u32 port, u32 to) {
  streams[port] = Stream{};
  streams[port].to = to;
  packet(port, to, REQUEST);
}

void stream_send(u32 port, const u8 *bytes, u32 size) {
  auto found = streams.find(port);
  if (found == streams.end()) return;
  found->second.waiting.insert(found->second.waiting.end(), bytes, bytes + size);
  stream_flows(port, found->second);
}

void stream_close(u32 port) {
  auto found = streams.find(port);
  if (found == streams.end()) return;
  packet(port, found->second.to, SHUTDOWN, nullptr, 0, 3);
  packet(port, found->second.to, RST);
  streams.erase(found);
}

u64 board_read(u64 address, u32 size) {
  if (address >> 12 == IOAPIC >> 12) return ioapic_read(address & 0xfff);
  if (address >= ECAM && address < ECAM + ECAM_SIZE) return space_read(0, address >> 15 & 31, address >> 12 & 7, address & 0xfff, size);
  for (auto &device : devices)
    if (device->decodes() && address >= device->bar() && address < device->bar() + BAR_SIZE) return device->read(u32(address - device->bar()), size);
  // The slots' and processors' control pages answer that nothing changed.
  if (address >= ECAM + ECAM_SIZE && address < ECAM + ECAM_SIZE + 0x2000) return 0;
  note("a read where nothing is", address);
  return ~0ull;
}

void board_write(u64 address, u64 value, u32 size) {
  if (address >> 12 == IOAPIC >> 12) return ioapic_write(address & 0xfff, u32(value));
  if (address >= ECAM && address < ECAM + ECAM_SIZE) return space_write(0, address >> 15 & 31, address >> 12 & 7, address & 0xfff, value, size);
  for (auto &device : devices)
    if (device->decodes() && address >= device->bar() && address < device->bar() + BAR_SIZE) return device->write(u32(address - device->bar()), value, size);
  if (address >= ECAM + ECAM_SIZE && address < ECAM + ECAM_SIZE + 0x2000) return;
  note("a write where nothing is", address, value);
}

u32 port_read(u16 port, u32 size) {
  if (port >= 0x3f8 && port < 0x400) return serial.read(port - 0x3f8);
  if (port == 0x71) return clock_read();
  if (port == 0x70) return clock_index;
  if (port >= 0x608 && port < 0x60c) return (u32(u64(host_now() * 3579.545)) & 0xffffff) >> (8 * (port - 0x608));
  if (port >= 0xcf8 && port < 0xcfc) return pci_address >> (8 * (port - 0xcf8));
  if (port >= 0xcfc && port < 0xd00) {
    if (!(pci_address >> 31)) return ~0u;
    return u32(space_read(pci_address >> 16 & 255, pci_address >> 11 & 31, pci_address >> 8 & 7, (pci_address & 0xfc) + port - 0xcfc, size));
  }
  if (port == 0x60 || port == 0x64 || (port >= 0x600 && port < 0x608)) return 0;
  return ~0u;
}

void port_write(u16 port, u32 value, u32 size) {
  if (port >= 0x3f8 && port < 0x400) return serial.write(port - 0x3f8, u8(value));
  if (port == 0x70) { clock_index = u8(value); return; }
  if (port == 0xcf8 && size == 4) { pci_address = value; return; }
  if (port >= 0xcfc && port < 0xd00) {
    if (pci_address >> 31) space_write(pci_address >> 16 & 255, pci_address >> 11 & 31, pci_address >> 8 & 7, (pci_address & 0xfc) + port - 0xcfc, value, size);
    return;
  }
  bool off = port == 0x600 && (value & 0x20) && (value >> 2 & 7) == 5, again = (port == 0x602 && value == 1) || (port == 0x64 && value == 0xfe);
  if (off || again) {
    note(off ? "the machine switches itself off" : "the machine restarts itself", port, value);
    powered_off = true, starts_anew = again;
    leave();
  }
}

void board_save(const State &came, Message &into) {
  // --- the interrupt controllers, of which the two old ones are never asked ---
  std::vector<std::vector<u8>> chips;
  for (const Bytes &chip : came.irqchips) chips.emplace_back(chip.at, chip.at + chip.size);
  if (chips.size() > 2) {
    u8 *chip = chips[2].data();
    // An edge that has reached a processor is over. What KVM still finds here it delivers once more.
    u32 waits = 0;
    for (u32 i = 0; i < 24; i++) waits |= (levels >> i & 1 && redirections[i] >> 15 & 1 ? 1u : 0u) << i;
    memcpy(chip + 16, &ioapic_select, 4), memcpy(chip + 20, &ioapic_id, 4), memcpy(chip + 24, &waits, 4);
    memcpy(chip + 32, redirections, sizeof redirections);
  }
  into.message(5, Message().bytes(1, clock_save(came)).messages(2, chips).done());

  // --- the serial port, the clock's index and the PCI address ---
  Message legacy, port;
  bool data = (serial.enable & 1) && !serial.in.empty(), empty = (serial.enable & 2) && serial.sent;
  port.number(1, serial.divisor_low).number(2, serial.divisor_high).number(3, serial.enable);
  port.number(4, (data || empty ? 0 : 1) | (empty ? 2 : 0) | (data ? 4 : 0)).number(5, serial.line).number(6, serial.read(5));
  port.number(7, serial.modem).number(8, 0xb0).number(9, serial.scratch);
  port.bytes(10, std::vector<u8>(serial.in.begin(), serial.in.end()));
  into.message(6, legacy.message(1, port.done()).number(2, clock_index).number(3, pci_address).done());

  // --- the devices ---
  std::vector<std::vector<u8>> all;
  for (size_t i = 0; i < devices.size() && i < came.devices.size(); i++) {
    const Virtio &device = *devices[i];
    const Device &is = device.is, &was = came.devices[i];
    Message made(was.raw);
    std::vector<u8> space(was.config.at, was.config.at + was.config.size);
    // What a driver can write there.
    for (u32 at : {0x04u, 0x05u, 0x10u, 0x11u, 0x12u, 0x13u, 0x14u, 0x15u, 0x16u, 0x17u, 0x3cu})
      if (at < space.size()) space[at] = device.space[at];
    if (u32 at = capability_msix(space)) space[at + 3] = u8((space[at + 3] & 0x3f) | is.enabled << 7 | is.masked << 6);
    made.bytes(3, space);
    std::vector<std::vector<u8>> queues, vectors;
    for (const Queue &q : is.queues) {
      Message queue;
      queue.number(1, q.size).number(2, q.vector).number(3, q.enabled).number(4, q.desc).number(5, q.avail).number(6, q.used);
      if (device.runs_queues() && q.enabled) queue.message(7, Message().number(1, q.next_avail).number(2, q.next_used).done());
      queues.push_back(queue.done());
    }
    Message transport(was.transport);
    transport.number(1, is.device_select).number(2, is.driver_select).number(3, is.driver_features).number(4, is.config_vector);
    transport.number(5, is.status).number(6, is.generation).number(7, is.queue_select).messages(8, queues);
    made.message(4, transport.done());
    for (const Vector &v : is.vectors)
      vectors.push_back(Message().number(1, v.low).number(2, v.high).number(3, v.data).number(4, v.control).number(5, v.pending).done());
    made.message(5, Message().number(1, is.enabled).number(2, is.masked).messages(3, vectors).done());
    all.push_back(made.done());
  }
  into.messages(7, all);
}

void board_restore(const State &state) {
  if (state.irqchips.size() > 2) {
    // chip_id, padding, then kvm_ioapic_state: base, select, id, irr, padding, redirections.
    const Bytes &chip = state.irqchips[2];
    ioapic_select = chip.get<u32>(16), ioapic_id = chip.get<u32>(20), levels = chip.get<u32>(24);
    for (u32 i = 0; i < 24; i++) redirections[i] = chip.get<u64>(32 + 8 * i);
  }
  serial.divisor_low = u8(state.divisor_low), serial.divisor_high = u8(state.divisor_high);
  serial.enable = u8(state.interrupt_enable), serial.line = u8(state.line_control);
  serial.modem = u8(state.modem_control), serial.scratch = u8(state.scratch);
  serial.in.assign(state.serial_in.begin(), state.serial_in.end());
  clock_index = u8(state.clock_index), pci_address = state.pci_address;
  const u32 host_bridge[4] = {0x0d571b36, 0, 0x06000000, 0};
  memcpy(bridge, host_bridge, sizeof host_bridge);

  static const u32 ids[] = {2, 1, 19, 27, 24, 5};
  static const u32 classes[] = {0x018000, 0x020000, 0x078000, 0x058000, 0x050000, 0x00ff00};
  for (const Device &device : state.devices) {
    auto made = std::make_unique<Virtio>();
    made->is = device;
    if (device.kind == ASSETS && ram.assets) {
      // Twenty bytes of head, the plan of the files, and from the next whole page on what the machine sees.
      u8 head[20];
      ram.assets->read(0, head, sizeof head);
      u64 plan;
      memcpy(&plan, head + 12, 8);
      ram.assets_from = (20 + plan + 4095) & ~4095ull;
      ram.assets_at = device.device_config.get<u64>(0);
    }
    if (device.kind == BLOCK) {
      for (auto &one : disks)
        if (one.second && (one.first == device.name || one.first.empty())) {
          made->own = std::move(one.second);
          break;
        }
      if (!made->own) host_failed(("the disk " + device.name + " did not come with the machine").c_str());
    }
    u8 *space = made->space;
    memcpy(space, device.config.at, std::min<size_t>(device.config.size, sizeof made->space));
    // What the driver read once and the state may leave out: who made it, its class, and its capabilities.
    u32 id = 0x1af4 | (0x1040 + ids[device.kind]) << 16, kind = classes[device.kind] << 8 | 1, sub = 0x1af4 | 0x40 << 16;
    memcpy(space, &id, 4), memcpy(space + 8, &kind, 4), memcpy(space + 0x2c, &sub, 4);
    space[6] |= 0x10;
    u32 at = 0x40, link = 0x34;
    auto capability = [&](u8 which, const std::vector<u8> &body) {
      space[link] = u8(at), space[at] = which, link = at + 1;
      memcpy(space + at + 2, body.data(), body.size());
      u32 here = at;
      at = (at + 2 + u32(body.size()) + 3) & ~3u;
      return here;
    };
    auto words = [](std::initializer_list<u32> list) {
      std::vector<u8> bytes(list.size() * 4);
      memcpy(bytes.data(), list.begin(), bytes.size());
      return bytes;
    };
    std::vector<u8> table = words({0, TABLE, PENDING});
    table.erase(table.begin(), table.begin() + 2);
    u16 control = u16(u16(device.vectors.size() - 1) | u16(device.enabled) << 15 | u16(device.masked) << 14);
    memcpy(table.data(), &control, 2);
    made->msix = capability(0x11, table);
    auto vendor = [&](u8 which, u32 offset, u32 size, bool notifies) {
      std::vector<u8> body = {u8(notifies ? 20 : 16), which, 0, 0, 0, 0};
      std::vector<u8> rest = notifies ? words({offset, size, 4}) : words({offset, size});
      body.insert(body.end(), rest.begin(), rest.end());
      capability(0x09, body);
    };
    vendor(1, 0, COMMON_END, false), vendor(3, ISR, 1, false), vendor(4, DEVICE, 0x1000, false);
    vendor(2, NOTIFY, u32(device.queues.size()) * 4, true);
    std::vector<u8> express(0x3a);
    express[0] = 0x92;
    capability(0x10, express);
    for (Queue &q : made->is.queues)
      if (!q.placed && q.enabled && q.size) q.next_avail = q.next_used = ram.get<u16>(q.used + 2);
    devices.push_back(std::move(made));
  }
  // What was asked before the machine stood still and not answered is answered now.
  for (auto &device : devices)
    for (u32 i = 0; i < device->is.queues.size(); i++)
      if (device->running()) device->kicked(i);
  if (Virtio *device = vsock()) device->connections_gone();
  serial.tell();
}

}  // namespace ferry

namespace ferry {
std::vector<u8> write_state(const State &came) {
  Message made(came.raw);
  processors_save(came, made);
  board_save(came, made);
  std::vector<u8> all = {'v', 'i', 'r', 't', 'a', 'x', '-', 's', 1, 0, 0, 0}, body = made.done();
  all.insert(all.end(), body.begin(), body.end());
  return all;
}
}  // namespace ferry
