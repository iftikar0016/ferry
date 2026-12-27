// Talks to the init that virtax puts into every machine, the way a virtax worker does: gRPC over HTTP/2 over the
// machine's vsock. That is how `vx machine exec` gets in, and how this page does: nothing has to be prepared in the
// machine for it.

const INIT = 7410;
const encoder = new TextEncoder();
const decoder = new TextDecoder();

const DATA = 0, HEADERS = 1, RESET = 3, SETTINGS = 4, PING = 6, GOAWAY = 7, WINDOW = 8;
const END_STREAM = 1, END_HEADERS = 4, ACK = 1;
const OURS = 1 << 20;

const joined = (...parts) => {
  const whole = new Uint8Array(parts.reduce((size, part) => size + part.length, 0));
  parts.reduce((at, part) => (whole.set(part, at), at + part.length), 0);
  return whole;
};
const u32 = (value) => new Uint8Array([value >>> 24, value >>> 16, value >>> 8, value]);
const read32 = (bytes, at) => ((bytes[at] << 24) | (bytes[at + 1] << 16) | (bytes[at + 2] << 8) | bytes[at + 3]) >>> 0;

// --- protocol buffers, as much as the calls below need ---------------------------------------------------------------

const varint = (value) => {
  const bytes = [];
  for (; value > 127; value = Math.floor(value / 128)) bytes.push((value & 127) | 128);
  bytes.push(value);
  return bytes;
};
const field = (number, value) => {
  if (typeof value === "number") return new Uint8Array([...varint(number << 3), ...varint(value)]);
  const bytes = typeof value === "string" ? encoder.encode(value) : value;
  return joined(new Uint8Array([...varint((number << 3) | 2), ...varint(bytes.length)]), bytes);
};
const message = (...fields) => joined(...fields);
/** The fields of a message: [number, value] with a number or bytes for a value. */
function* fields(bytes) {
  let at = 0;
  const number = () => {
    let value = 0, by = 1, byte;
    do { byte = bytes[at++]; value += (byte & 127) * by; by *= 128; } while (byte & 128);
    return value;
  };
  while (at < bytes.length) {
    const tag = number(), kind = tag & 7;
    if (kind === 0) yield [tag >>> 3, number()];
    else if (kind === 2) { const size = number(); yield [tag >>> 3, bytes.subarray(at, at + size)]; at += size; }
    else at += kind === 1 ? 8 : 4;
  }
}

// --- one HTTP/2 connection -------------------------------------------------------------------------------------------

const literal = (name, value) => [0, name.length, ...encoder.encode(name), ...long(value.length), ...encoder.encode(value)];
const long = (size) => (size < 127 ? [size] : [127, ...varint(size - 127)]);
const headers = (path) => new Uint8Array([
  0x83, 0x86, 4, ...long(path.length), ...encoder.encode(path), 1, 7, ...encoder.encode("machine"),
  ...literal("content-type", "application/grpc"), ...literal("te", "trailers"),
]);

class Connection {
  constructor(send) {
    this.write = send;
    this.calls = new Map();
    this.next = 1;
    this.kept = new Uint8Array(0);
    this.room = 65535;
    this.eachRoom = 65535;
    this.took = 0;
    // The window for each call, no pushes, and a far larger window for them all together.
    const settings = new Uint8Array([0, 2, 0, 0, 0, 0, 0, 4, ...u32(OURS)]);
    send(joined(encoder.encode("PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n"), this.frame(SETTINGS, 0, 0, settings), this.frame(WINDOW, 0, 0, u32(OURS * 8))));
  }

  frame(kind, flags, call, body) {
    const head = new Uint8Array([body.length >>> 16, body.length >>> 8, body.length, kind, flags, ...u32(call)]);
    return joined(head, body);
  }

  /** Begins a call. `said` is told each answer, `over` that there are no more, and whether there was any. */
  call(path, said, over) {
    const id = this.next;
    this.next += 2;
    const call = { said, over, kept: new Uint8Array(0), room: this.eachRoom, waiting: [], ends: false, answered: false, took: 0 };
    this.calls.set(id, call);
    this.write(this.frame(HEADERS, END_HEADERS, id, headers(path)));
    return {
      send: (bytes) => { call.waiting.push(joined(new Uint8Array([0]), u32(bytes.length), bytes)); this.flows(id, call); },
      end: () => { call.ends = true; this.flows(id, call); },
      stop: () => { if (this.calls.delete(id)) this.write(this.frame(RESET, 0, id, u32(8))); },
    };
  }

  flows(id, call) {
    while (call.waiting.length) {
      const first = call.waiting[0], size = Math.min(first.length, 16384, call.room, this.room);
      if (size <= 0) return;
      call.room -= size;
      this.room -= size;
      const last = call.ends && call.waiting.length === 1 && size === first.length;
      this.write(this.frame(DATA, last ? END_STREAM : 0, id, first.subarray(0, size)));
      if (size === first.length) call.waiting.shift();
      else call.waiting[0] = first.subarray(size);
      if (last) return;
    }
    if (call.ends && !call.ended) { call.ended = true; this.write(this.frame(DATA, END_STREAM, id, new Uint8Array(0))); }
  }

  over(id) {
    const call = this.calls.get(id);
    if (!call) return;
    this.calls.delete(id);
    call.over(call.answered);
  }

  came(bytes) {
    let all = this.kept.length ? joined(this.kept, bytes) : bytes, at = 0;
    while (all.length - at >= 9) {
      const size = (all[at] << 16) | (all[at + 1] << 8) | all[at + 2];
      if (all.length - at - 9 < size) break;
      this.framed(all[at + 3], all[at + 4], read32(all, at + 5) & 0x7fffffff, all.subarray(at + 9, at + 9 + size));
      at += 9 + size;
    }
    this.kept = all.slice(at);
  }

  framed(kind, flags, id, body) {
    const call = this.calls.get(id);
    switch (kind) {
      case SETTINGS:
        if (flags & ACK) return;
        for (let at = 0; at + 6 <= body.length; at += 6) {
          if (((body[at] << 8) | body[at + 1]) !== 4) continue;
          const room = read32(body, at + 2);
          for (const one of this.calls.values()) one.room += room - this.eachRoom;
          this.eachRoom = room;
        }
        this.write(this.frame(SETTINGS, ACK, 0, new Uint8Array(0)));
        for (const [other, one] of this.calls) this.flows(other, one);
        return;
      case PING: if (!(flags & ACK)) this.write(this.frame(PING, ACK, 0, body)); return;
      case WINDOW: {
        const more = read32(body, 0);
        if (id === 0) { this.room += more; for (const [other, one] of this.calls) this.flows(other, one); }
        else if (call) { call.room += more; this.flows(id, call); }
        return;
      }
      case DATA:
        this.took += body.length;
        if (this.took > OURS) { this.write(this.frame(WINDOW, 0, 0, u32(this.took))); this.took = 0; }
        if (call) {
          call.took += body.length;
          if (call.took > OURS / 2) { this.write(this.frame(WINDOW, 0, id, u32(call.took))); call.took = 0; }
          let kept = joined(call.kept, body);
          while (kept.length >= 5 && kept.length - 5 >= read32(kept, 1)) {
            const size = read32(kept, 1);
            call.answered = true;
            call.said(kept.subarray(5, 5 + size));
            kept = kept.slice(5 + size);
          }
          call.kept = kept;
        }
        if (flags & END_STREAM) this.over(id);
        return;
      case HEADERS: if (flags & END_STREAM) this.over(id); return;
      case RESET: this.over(id); return;
      case GOAWAY: return;
    }
  }

  gone() { for (const id of [...this.calls.keys()]) this.over(id); }
}

// --- what one can do inside ------------------------------------------------------------------------------------------

/** The way into a machine. `wire` opens, sends on and closes connections of its vsock. */
export class Inside {
  constructor(wire) {
    this.wire = wire;
    // Not the numbers another page began with: the machine may still know connections that came from there.
    this.port = (1 << 20) + crypto.getRandomValues(new Uint32Array(1))[0] % (1 << 28);
    this.connection = null;
  }

  /** What the machine's vsock says of a connection: 1 it stands, 2 bytes came, 3 it is over. */
  heard(port, what, bytes) {
    if (port !== this.port || !this.waiting) return;
    if (what === 1) { this.waiting.is = true; this.waiting.stands(); }
    if (what === 2) this.connection?.came(bytes);
    // One that is refused before it stands is tried again a few times: init may only just be there.
    if (what === 3 && !this.waiting.is && (this.waiting.tries = (this.waiting.tries ?? 0) + 1) < 20) {
      const waiting = this.waiting;
      setTimeout(() => { if (this.waiting === waiting) this.wire.open(waiting.port = ++this.port, INIT); }, 50 * waiting.tries);
      return;
    }
    if (what === 3) { const gone = this.connection; this.connection = this.waiting = null; gone?.gone(); }
  }

  async connected() {
    if (!this.waiting) {
      this.port++;
      const waiting = { port: this.port };
      waiting.stood = new Promise((stands) => { waiting.stands = stands; });
      this.waiting = waiting;
      this.wire.open(this.port, INIT);
      waiting.stood = waiting.stood.then(() => (this.connection = new Connection((bytes) => this.wire.send(waiting.port, bytes))));
    }
    return this.waiting.stood;
  }

  /**
   * Runs a command. `says` is told what it writes, `ends` how it ended: a code, a signal's name, or null when the
   * machine did not answer. With `terminal` it has one of that size.
   */
  async run(command, { terminal, env = {}, user, says, ends }) {
    const connection = await this.connected();
    let how = null;
    const call = connection.call("/virtax.init.Init/Exec", (bytes) => {
      for (const [number, value] of fields(bytes)) {
        if (number === 1 || number === 2) says(value, number === 2);
        if (number === 3) { how = 0; for (const [which, end] of fields(value)) how = which === 1 ? end | 0 : decoder.decode(end); }
      }
    }, () => ends(how));
    const size = ({ columns, rows }) => message(field(1, columns), field(2, rows));
    call.send(message(
      ...command.map((word) => field(1, word)),
      ...Object.entries(env).map(([name, value]) => field(3, message(field(1, name), field(2, value)))),
      ...(user ? [field(4, user)] : []),
      ...(terminal ? [field(5, size(terminal))] : []),
    ));
    const typed = (bytes) => call.send(field(7, bytes));
    if (!terminal) typed(field(4, 1));
    return {
      type: (bytes) => typed(field(1, field(1, bytes))),
      resize: (to) => typed(field(2, size(to))),
      stop: () => call.stop(),
    };
  }

  /** The whole of what a command writes, and how it ended. */
  output(command, options = {}) {
    return new Promise((done) => {
      const parts = [];
      this.run(command, { ...options, says: (bytes) => parts.push(bytes.slice()), ends: (how) => done({ how, bytes: joined(...parts), text: decoder.decode(joined(...parts)) }) });
    });
  }

  /** A connection to a port inside the machine. `says` is told what comes, `ends` that it is over. */
  async tunnel(port, { says, ends }) {
    const connection = await this.connected();
    const call = connection.call("/virtax.init.Init/Tunnel", (bytes) => {
      for (const [number, value] of fields(bytes)) if (number === 1) says(value);
    }, ends);
    call.send(field(1, field(1, field(1, port))));
    return { send: (bytes) => call.send(field(2, field(1, bytes))), end: () => call.end(), stop: () => call.stop() };
  }
}
