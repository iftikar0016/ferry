// Reads virtax's saved state: twelve bytes of head, then protocol buffers with the kernel's structures inside.
#include "state.h"

#include <algorithm>
#include <cstring>

namespace ferry {
namespace {

struct Field {
  u32 number = 0, kind = 0;
  u64 value = 0;
  Bytes bytes;
};

/// Walks the fields of one message.
struct Fields {
  Bytes from;
  size_t at = 0;
  bool good = true;

  explicit Fields(Bytes bytes) : from(bytes) {}

  u64 number() {
    u64 value = 0;
    for (u32 shift = 0; shift < 64; shift += 7) {
      if (at >= from.size) break;
      u8 byte = from.at[at++];
      value |= u64(byte & 127) << shift;
      if (byte < 128) return value;
    }
    good = false;
    return 0;
  }

  bool next(Field &field) {
    if (!good || at >= from.size) return false;
    u64 tag = number();
    field.number = u32(tag >> 3);
    field.kind = tag & 7;
    field.value = 0;
    field.bytes = Bytes{};
    switch (field.kind) {
      case 0: field.value = number(); break;
      case 1: field.value = from.get<u64>(at); at += 8; break;
      case 5: field.value = from.get<u32>(at); at += 4; break;
      case 2: {
        u64 size = number();
        if (size > from.size - at) { good = false; return false; }
        field.bytes = Bytes{from.at + at, size_t(size)};
        at += size;
        break;
      }
      default: good = false;
    }
    if (at > from.size) good = false;
    return good;
  }
};

Processor processor(Bytes bytes) {
  Processor out;
  out.raw = bytes;
  Field f;
  for (Fields fields(bytes); fields.next(f);) {
    switch (f.number) {
      case 1:
        out.cpuid.push_back({f.bytes.get<u32>(0), f.bytes.get<u32>(4), f.bytes.get<u32>(8), f.bytes.get<u32>(12),
                             f.bytes.get<u32>(16), f.bytes.get<u32>(20), f.bytes.get<u32>(24)});
        break;
      case 2: out.mp_state = f.bytes; break;
      case 3: out.regs = f.bytes; break;
      case 4: out.sregs = f.bytes; break;
      case 5: out.xsave = f.bytes; break;
      case 6: out.xcrs = f.bytes; break;
      case 7: out.debug = f.bytes; break;
      case 8: out.lapic = f.bytes; break;
      case 9: {
        Msr msr{0, 0};
        Field g;
        for (Fields inner(f.bytes); inner.next(g);) (g.number == 1 ? (void)(msr.index = u32(g.value)) : (void)(msr.data = g.value));
        out.msrs.push_back(msr);
        break;
      }
      case 10: out.events = f.bytes; break;
      case 11: out.tsc_khz = u32(f.value); break;
    }
  }
  return out;
}

Queue queue(Bytes bytes) {
  Queue out;
  out.vector = 0;
  Field f, g;
  for (Fields fields(bytes); fields.next(f);) {
    switch (f.number) {
      case 1: out.size = u32(f.value); break;
      case 2: out.vector = u32(f.value); break;
      case 3: out.enabled = f.value; break;
      case 4: out.desc = f.value; break;
      case 5: out.avail = f.value; break;
      case 6: out.used = f.value; break;
      case 7:
        out.placed = true;
        for (Fields inner(f.bytes); inner.next(g);) (g.number == 1 ? out.next_avail : out.next_used) = u16(g.value);
        break;
    }
  }
  return out;
}

Device device(Bytes bytes) {
  Device out;
  out.raw = bytes;
  Field f, g, h;
  for (Fields fields(bytes); fields.next(f);) {
    switch (f.number) {
      case 1: out.kind = Kind(f.value); break;
      case 2: out.name.assign(reinterpret_cast<const char *>(f.bytes.at), f.bytes.size); break;
      case 3: out.config = f.bytes; break;
      case 4:
        out.config_vector = 0;
        out.transport = f.bytes;
        for (Fields inner(f.bytes); inner.next(g);) {
          switch (g.number) {
            case 1: out.device_select = u32(g.value); break;
            case 2: out.driver_select = u32(g.value); break;
            case 3: out.driver_features = g.value; break;
            case 4: out.config_vector = u32(g.value); break;
            case 5: out.status = u32(g.value); break;
            case 6: out.generation = u32(g.value); break;
            case 7: out.queue_select = u32(g.value); break;
            case 8: out.queues.push_back(queue(g.bytes)); break;
          }
        }
        break;
      case 5:
        for (Fields inner(f.bytes); inner.next(g);) {
          switch (g.number) {
            case 1: out.enabled = g.value; break;
            case 2: out.masked = g.value; break;
            case 3: {
              Vector vector;
              vector.control = 0;
              for (Fields deepest(g.bytes); deepest.next(h);) {
                switch (h.number) {
                  case 1: vector.low = u32(h.value); break;
                  case 2: vector.high = u32(h.value); break;
                  case 3: vector.data = u32(h.value); break;
                  case 4: vector.control = u32(h.value); break;
                  case 5: vector.pending = h.value; break;
                }
              }
              out.vectors.push_back(vector);
              break;
            }
          }
        }
        break;
      case 6: out.slot = u32(f.value); break;
      case 7: out.device_config = f.bytes; break;
    }
  }
  return out;
}

}  // namespace

u64 Processor::msr(u32 index, u64 otherwise) const {
  for (const Msr &msr : msrs)
    if (msr.index == index) return msr.data;
  return otherwise;
}

bool read_state(Bytes bytes, State &state) {
  if (bytes.size < 12 || memcmp(bytes.at, "virtax-s\1\0\0\0", 12) != 0) return false;
  state.raw = Bytes{bytes.at + 12, bytes.size - 12};
  Fields fields(state.raw);
  Field f, g, h;
  while (fields.next(f)) {
    switch (f.number) {
      case 3: state.memory = f.value; break;
      case 4: state.processors.push_back(processor(f.bytes)); break;
      case 5:
        for (Fields chips(f.bytes); chips.next(g);) {
          if (g.number == 1) state.clock = g.bytes;
          if (g.number == 2) state.irqchips.push_back(g.bytes);
        }
        break;
      case 6:
        for (Fields legacy(f.bytes); legacy.next(g);) {
          if (g.number == 2) state.clock_index = u32(g.value);
          if (g.number == 3) state.pci_address = u32(g.value);
          if (g.number != 1) continue;
          for (Fields serial(g.bytes); serial.next(h);) {
            switch (h.number) {
              case 1: state.divisor_low = u32(h.value); break;
              case 2: state.divisor_high = u32(h.value); break;
              case 3: state.interrupt_enable = u32(h.value); break;
              case 5: state.line_control = u32(h.value); break;
              case 7: state.modem_control = u32(h.value); break;
              case 9: state.scratch = u32(h.value); break;
              case 10: state.serial_in.assign(h.bytes.at, h.bytes.at + h.bytes.size); break;
            }
          }
        }
        break;
      case 7: state.devices.push_back(device(f.bytes)); break;
    }
  }
  return fields.good && !state.processors.empty();
}

namespace {
void put_number(std::vector<u8> &into, u64 value) {
  for (; value > 127; value >>= 7) into.push_back(u8(value) | 128);
  into.push_back(u8(value));
}
}  // namespace

Message::Message(Bytes from) {
  Fields fields(from);
  Field f;
  for (size_t at = 0; fields.next(f); at = fields.at) fields_.emplace_back(f.number, std::vector<u8>(from.at + at, from.at + fields.at));
}

void Message::drop(u32 field) {
  std::erase_if(fields_, [&](const auto &one) { return one.first == field; });
}

Message &Message::number(u32 field, u64 value) {
  drop(field);
  if (!value) return *this;
  std::vector<u8> made;
  put_number(made, field << 3), put_number(made, value);
  fields_.emplace_back(field, std::move(made));
  return *this;
}

Message &Message::bytes(u32 field, const std::vector<u8> &value) {
  if (value.empty()) return drop(field), *this;
  return message(field, value);
}

Message &Message::messages(u32 field, const std::vector<std::vector<u8>> &values) {
  drop(field);
  for (const std::vector<u8> &value : values) {
    std::vector<u8> made;
    put_number(made, field << 3 | 2), put_number(made, value.size());
    made.insert(made.end(), value.begin(), value.end());
    fields_.emplace_back(field, std::move(made));
  }
  return *this;
}

std::vector<u8> Message::done() const {
  std::vector<const std::pair<u32, std::vector<u8>> *> order;
  for (const auto &one : fields_) order.push_back(&one);
  std::stable_sort(order.begin(), order.end(), [](auto *a, auto *b) { return a->first < b->first; });
  std::vector<u8> made;
  for (const auto *one : order) made.insert(made.end(), one->second.begin(), one->second.end());
  return made;
}

}  // namespace ferry
