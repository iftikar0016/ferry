// A machine on a visit lives here: not a copy but the machine itself, which its server has let go. What is said to it comes
// over one line from that server, and what it answers goes back the same way.
//
// The machine changes, and every few milliseconds it is told what has changed, as one round, with the answers it gave
// meanwhile behind it. The server lets those answers out only once it has the whole round. So nobody outside ever hears of
// something that is not safe there, and when this tab is closed the server goes on from the last whole round.
import make from "./machine.js";
import { Inside } from "./inside.js";

const PIECE = 65536;
/// At most so many rounds are on their way, and one begins at the latest after so many milliseconds when something changed.
const UNDER_WAY = 2, LATEST = 100;
/// How long the machine runs at a time, in milliseconds.
const SLICE = 4;
const encoder = new TextEncoder(), decoder = new TextDecoder();
const say = (what, more = {}, moved = []) => postMessage({ what, ...more }, moved);
const joined = (...parts) => {
  const all = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  parts.reduce((at, part) => (all.set(part, at), at + part.length), 0);
  return all;
};
const u32 = (...numbers) => new Uint8Array(new Uint32Array(numbers).buffer);
const program = async (name) => {
  const answer = await fetch(new URL(name, import.meta.url));
  if (!answer.ok) throw new Error(`${name}: the server answers ${answer.status}`);
  return WebAssembly.compileStreaming(new Response(answer.body.pipeThrough(new DecompressionStream("gzip")), { headers: { "content-type": "application/wasm" } }));
};

/** The page's Rust code, which seals and opens what goes over the line. */
class Seals {
  constructor(exports) { this.x = exports; }
  hand(...parts) {
    const at = this.x.room(parts.reduce((sum, part) => sum + part.length, 0)), memory = new Uint8Array(this.x.memory.buffer);
    parts.reduce((to, part) => (memory.set(part, to), to + part.length), at);
  }
  answer(at) {
    const bytes = new Uint8Array(this.x.memory.buffer, at || this.x.answer(), this.x.answered());
    if (!at) throw new Error(decoder.decode(bytes));
    return bytes;
  }
  begin(key, server, tab) { this.hand(encoder.encode(key), server, tab); this.answer(this.x.line(key.length)); }
  seal(...parts) { this.hand(...parts); return this.answer(this.x.line_seal()).slice(); }
  open(sealed) { this.hand(sealed); return this.answer(this.x.line_open()).slice(); }
  piece(part, at, sealed) { this.hand(sealed); return this.answer(this.x.line_piece(part, at)); }
}

let machine, seals, socket, inside, visit, runs = false, over = false;
let sent = 0, last = 0, told = 0;
/// The rounds: the number of the last one, how many the server has, when the last began, and the answers that wait for the next.
let number = 0, kept = 0, began = 0, answers = [], largest = 0;

const tell = (kind, ...parts) => {
  if (over || socket.readyState !== WebSocket.OPEN) return;
  const sealed = seals.seal(encoder.encode(kind), ...parts);
  socket.send(sealed);
  sent += sealed.length;
  last = performance.now();
};
/** The machine is not run any more, and nothing is said. What it does from here on nobody would hear. */
const ends = (why, home = false, more = {}) => {
  if (over) return;
  over = true;
  runs = false;
  clearTimeout(rests);
  socket?.close();
  say("over", { why, home, ...more });
};
const hand = (bytes, does) => {
  const at = machine._ferry_room(bytes.length);
  machine.HEAPU8.set(bytes, at);
  const answer = does(at, bytes.length);
  machine._ferry_free(at);
  return answer;
};

/// Pieces that came with others, still sealed, under their part and number: at most so many. And where the last answer ended,
/// with how many pieces it had.
const AHEAD = 64, FEW = 4, MANY = 32;
const ahead = new Map();
let until = "", many = FEW;
/// The files that virtax shows a machine, its first program among them, sealed. Whatever it does first needs many of them.
const shown = new Map();

/** The pieces in an answer, each with its size before it: there are fewer than were asked for at the end of a disk. */
function* those(answer) {
  const all = new Uint8Array(answer), sizes = new DataView(answer);
  for (let from = 0, size; from + 4 <= all.length; from += 4 + size) {
    size = sizes.getUint32(from, true);
    yield all.slice(from + 4, from + 4 + size);
  }
}

/** Brings all that virtax shows the machine, while that still runs on its server. What does not come so is fetched when it is
 *  needed, as pieces of a disk are. */
async function shows(size) {
  let next = 0;
  const brings = async () => {
    for (let at; (at = next) < Math.ceil(size / PIECE) && !over; ) {
      next += MANY;
      const answer = await fetch(new URL(`piece/${visit}/1/${at}/${MANY}`, import.meta.url));
      if (!answer.ok) return;
      let number = at;
      for (const sealed of those(await answer.arrayBuffer())) shown.set(number++, sealed);
    }
  };
  await Promise.allSettled([brings(), brings(), brings()]);
}

/** A part of the machine that has not come: it stands still until this is here. On a far line each question costs the way there
 *  and back, and a program is many pieces that are read one after the other. So a few that follow come with each, and twice as
 *  many each time when they were the right ones. */
function piece(part, at, into) {
  for (let tries = 0; ; tries++) {
    try {
      let sealed = part === 1 ? shown.get(at) : undefined;
      if (sealed) shown.delete(at);
      else {
        if (!ahead.has(`${part}/${at}`)) asks(part, at);
        sealed = ahead.get(`${part}/${at}`);
        ahead.delete(`${part}/${at}`);
      }
      return void machine.HEAPU8.set(seals.piece(part, at, sealed), into);
    } catch (error) { if (tries === 2) throw new Error(`a part of the machine does not come: ${error.message}`); }
  }
}

function asks(part, at) {
  many = until === `${part}/${at}` ? Math.min(2 * many, MANY) : FEW;
  const ask = new XMLHttpRequest();
  ask.open("GET", new URL(`piece/${visit}/${part}/${at}/${many}`, import.meta.url), false);
  ask.responseType = "arraybuffer";
  ask.timeout = 4000;
  ask.send();
  if (ask.status !== 200) throw new Error(`the server answers ${ask.status}`);
  let number = at;
  for (const sealed of those(ask.response)) { ahead.set(`${part}/${number++}`, sealed); told++; }
  if (number === at) throw new Error("the server sends nothing");
  until = `${part}/${number}`;
  for (const old of ahead.keys()) { if (ahead.size <= AHEAD) break; if (old !== `${part}/${at}`) ahead.delete(old); }
}

/** Tells the server what has changed. `how` is 1 for the last round before it goes home, 2 when it has switched itself off, 3 when it
 *  wants to start anew. */
function round(how = 0) {
  const at = machine._ferry_round(), changes = machine.HEAPU8.subarray(at, at + machine._ferry_told());
  number++;
  began = performance.now();
  largest = Math.max(largest, changes.length);
  tell("r", u32(number), new Uint8Array([how]), u32(changes.length), changes, ...answers);
  answers = [];
}

const does = {
  /// The machine is about to come: how large its parts are.
  b(bytes) {
    const { name, memory, assets, disks, session } = JSON.parse(decoder.decode(bytes));
    visit = session;
    [{ name: "", size: memory }, { name: "", size: assets }, ...disks].forEach((part, index) => {
      const fits = hand(encoder.encode(part.name || " "), (at) => machine._ferry_part(part.size, at, part.name.length));
      if (!fits) throw new Error("this browser has no room for a machine as large as this");
      if (index) for (let at = 0; at < Math.ceil(part.size / PIECE); at++) machine._ferry_missing(index, at);
    });
    shows(assets);
    say("comes", { name, memory });
  },
  /// Pages of its memory: their numbers, then what is not as it was in each. One whose highest bit is set holds zeros.
  m(bytes) {
    const count = new DataView(bytes.buffer, bytes.byteOffset).getUint32(0, true), pages = new Uint32Array(bytes.slice(4, 4 + 4 * count).buffer);
    hand(bytes.subarray(4 + 4 * count), (at) => { for (const page of pages) { const zeros = page >>> 31; machine._ferry_lay(page & 0x7fffffff, zeros ? 0 : at); if (!zeros) at += 4096; } });
    tell("a");
    say("memory", { bytes: count * 4096 });
  },
  /// It is held still there, and its own from here on: how long it has been, and the state it goes on with.
  s(bytes) {
    const held = new DataView(bytes.buffer, bytes.byteOffset).getFloat64(0, true), state = bytes.subarray(8);
    machine.HEAPU8.set(state, machine._ferry_state(state.length));
    if (!machine._ferry_visit(held)) throw new Error("the machine's state cannot be read");
    inside = new Inside({
      open: (port, to) => { machine._ferry_connect(port, to); wake(); },
      send: (port, some) => { hand(some, (at, size) => machine._ferry_send(port, at, size)); wake(); },
      close: (port) => { machine._ferry_close(port); wake(); },
    });
    runs = true;
    round();
    say("runs");
    loop();
  },
  /// Frames for its network card.
  f(bytes) {
    const view = new DataView(bytes.buffer, bytes.byteOffset);
    for (let at = 0; at < bytes.length; ) {
      const size = view.getUint32(at, true);
      if (runs) hand(bytes.subarray(at + 4, at + 4 + size), (from, length) => machine._ferry_frame_whole(from, length));
      at += 4 + size;
    }
    wake();
  },
  /// The server has this round.
  k(bytes) { kept = new DataView(bytes.buffer, bytes.byteOffset).getUint32(0, true); if (runs) tells(rested); },
  /// It is called home.
  h() { if (runs) { runs = false; clearTimeout(rests); round(1); say("leaves"); } },
  w(bytes) { say("words", JSON.parse(decoder.decode(bytes))); },
  e(bytes) { const { why, home, ...more } = JSON.parse(decoder.decode(bytes)); ends(why, home, more); },
};

/** Begins a round when there is reason to, and room for it on the line. */
function tells(idle = false) {
  if (number - kept >= UNDER_WAY) return;
  const since = performance.now() - began;
  // Whoever waits for an answer waits for the round. So one begins as soon as the machine has nothing to do for the moment.
  if (answers.length ? idle || since >= SLICE : since >= LATEST && (machine._ferry_changed() || since >= 1000)) round();
}

const turn = new MessageChannel();
let rests = 0, busy = 0, turning = false, rested = false;
const soon = () => { if (!turning) { turning = true; turn.port2.postMessage(0); } };
turn.port1.onmessage = () => { turning = false; loop(); };
const wake = () => { if (runs) { clearTimeout(rests); soon(); } };
function loop() {
  clearTimeout(rests);
  if (!runs) return;
  try {
    const since = performance.now(), rest = machine._ferry_run(SLICE);
    busy += performance.now() - since;
    if (rest < 0) { runs = false; round(machine._ferry_anew() ? 3 : 2); return say("off"); }
    rested = rest > 0;
    tells(rested);
    if (rest > 1) rests = setTimeout(loop, Math.min(rest, LATEST));
    else soon();
  } catch (error) { fails(error); }
}
const fails = (error) => ends(error.message, false, { where: error.stack });

async function open(key) {
  const [code, reading] = await Promise.all([program("machine.z"), program("page.z")]);
  seals = new Seals((await WebAssembly.instantiate(reading, {})).exports);
  machine = await make({
    instantiateWasm: (imports, done) => { WebAssembly.instantiate(code, imports).then((instance) => done(instance, code), fails); return {}; },
    // The world outside does not wait for this machine, so its time goes on whatever it waits for.
    stood: 0,
    piece,
    said: (bytes) => say("console", { bytes }),
    note: (words) => say("note", { words }),
    stream: (port, what, bytes) => inside.heard(port, what, bytes),
    frame: (bytes) => { answers.push(u32(bytes.length), bytes); },
  });
  const mine = crypto.getRandomValues(new Uint8Array(16));
  let theirs = null;
  socket = new WebSocket(new URL("line", import.meta.url).href.replace(/^http/, "ws"));
  socket.binaryType = "arraybuffer";
  socket.onopen = () => socket.send(mine);
  socket.onclose = () => ends("the line to its server is cut");
  socket.onmessage = ({ data }) => {
    try {
      const bytes = new Uint8Array(data);
      if (!theirs) { theirs = bytes; seals.begin(key, theirs, mine); return tell("h", encoder.encode(JSON.stringify({ version: 1 }))); }
      const message = seals.open(bytes);
      does[String.fromCharCode(message[0])]?.(message.subarray(1));
    } catch (error) { fails(error); }
  };
  // The server takes a tab that says nothing for lost, and so does this one its server.
  setInterval(() => { if (!over && theirs && performance.now() - last > 400) tell("l"); }, 250);
}

let before = { at: performance.now(), count: 0, sent: 0 };
setInterval(() => {
  if (!runs) return;
  const at = performance.now(), count = machine._ferry_count(), seconds = (at - before.at) / 1000;
  say("goes", { speed: (count - before.count) / 1000 / Math.max(busy, 0.001), works: busy / (at - before.at), line: (sent - before.sent) / seconds, rounds: number, waits: number - kept, told, largest });
  before = { at, count, sent };
  busy = 0;
}, 500);

const processes = new Map();
const asked = {
  open: ({ key }) => open(key).catch(fails),
  home: () => tell("h"),
  run: async ({ id, command, terminal, env }) => {
    processes.set(id, await inside.run(command, {
      terminal, env,
      says: (bytes, errors) => say("wrote", { id, bytes: bytes.slice(), errors }),
      ends: (how) => { processes.delete(id); say("ended", { id, how }); },
    }));
  },
  type: ({ id, bytes }) => processes.get(id)?.type(bytes),
  resize: ({ id, terminal }) => processes.get(id)?.resize(terminal),
  stop: ({ id }) => processes.get(id)?.stop(),
  look: () => machine?._ferry_look(),
};
onmessage = ({ data }) => { asked[data.does]?.(data); wake(); };
