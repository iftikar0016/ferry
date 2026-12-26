// The machine lives here, in a worker of the page: its processor and devices, the pieces it is made of, and the way
// into it. The page only shows what this says.
import make from "./machine.js";
import { Inside } from "./inside.js";

const PIECE = 65536, PAGE = 4096;
/// Packs are fetched in blocks of this size.
const BLOCK = 32 << 10;
/// When one piece of a pack is needed, what lies beside it is often needed next. This much comes with it: what the line
/// brings in a tenth of a second, within bounds.
let along = 128 << 10, pace = 0;
const measured = (bytes, milliseconds) => {
  if (bytes < 1 << 16) return;
  pace = bytes / Math.max(milliseconds, 1) * 1000;
  along = Math.min(Math.max(pace / 10, 32 << 10), 1 << 20);
};
/// On a line of at least so many bytes a second the rest of a machine of at most this size comes by itself.
const FAST = 1 << 20, MOST = 256 << 20;
const encoder = new TextEncoder(), decoder = new TextDecoder();
const say = (what, more = {}, moved = []) => postMessage({ what, ...more }, moved);
/** What happened when, since the page was asked for, for whoever has to find out why a visit was slow. */
const went = (...words) => say("went", { words: [Math.round(performance.timeOrigin + performance.now()), ...words] });
went("here");

/** The address to ask at, by how often it was asked before. A host's cache can be stuck on a file it is only just getting,
 *  and then everyone who asks for it waits, for up to a minute. Every other time one letter of the name is therefore written
 *  as its number: the same file to the host, and another one to its cache. */
const spelt = (url, tries) => {
  if (tries % 2 === 0) return url;
  const at = url.lastIndexOf("/") + 1 + (tries >> 1) % 8;
  return `${url.slice(0, at)}%${url.charCodeAt(at).toString(16)}${url.slice(at + 1)}`;
};

// --- the bill and the pieces -----------------------------------------------------------------------------------------

/** The Rust half: the same code a virtax worker reads bills and pieces with. */
class Reader {
  constructor(exports) { this.x = exports; }
  hand(...parts) {
    const at = this.x.room(parts.reduce((size, part) => size + part.length, 0));
    const memory = new Uint8Array(this.x.memory.buffer);
    parts.reduce((to, part) => (memory.set(part, to), to + part.length), at);
  }
  answer(at) {
    const bytes = new Uint8Array(this.x.memory.buffer, at || this.x.answer(), this.x.answered());
    if (!at) throw new Error(decoder.decode(bytes));
    return bytes;
  }
  /** The front of a bill, of which `begins` is the beginning; null when more of it has to come. */
  open(key, begins) {
    this.hand(encoder.encode(key), begins);
    const said = this.answer(this.x.unlock(key.length));
    return said.length ? JSON.parse(decoder.decode(said)) : null;
  }
  rest(bytes) {
    this.hand(bytes);
    this.answer(this.x.rest());
  }
  pieces(part) {
    const bytes = this.answer(this.x.pieces(part)).slice();
    return new Uint32Array(bytes.buffer);
  }
  /** The pages the machine needs first: which part and page each is, and what it holds. */
  first(which, sealed) {
    this.hand(sealed);
    const bytes = this.answer(this.x.first(which)), numbers = new DataView(bytes.buffer, bytes.byteOffset);
    const count = numbers.getUint32(0, true), holds = 4 + count * 8;
    return Array.from({ length: count }, (_, i) => ({
      part: numbers.getUint32(4 + i * 8, true), page: numbers.getUint32(8 + i * 8, true), bytes: bytes.subarray(holds + i * PAGE, holds + (i + 1) * PAGE),
    }));
  }
  piece(part, at, sealed) {
    this.hand(sealed);
    return this.answer(this.x.piece(part, at));
  }
}

/** The packs, of which some blocks are here. Nothing is fetched twice. */
class Packs {
  constructor(base, packs) {
    this.base = base;
    this.packs = packs.map(({ digest, size }) => ({ digest, size, bytes: null, here: new Uint8Array(Math.ceil(size / BLOCK)), spelling: 0 }));
    this.whole = packs.reduce((all, { size }) => all + size, 0);
    this.fetched = 0;
    this.asked = 0;
  }
  url(pack) { return `${this.base}/packs/${this.packs[pack].digest}`; }
  /** The first stretch of missing blocks in a part of a pack, with up to `more` bytes that follow it; null when all is here. */
  missing(pack, from, until, more = 0) {
    const { here, size } = this.packs[pack], last = Math.ceil(until / BLOCK);
    let first = Math.floor(from / BLOCK);
    while (first < last && here[first]) first++;
    if (first >= last) return null;
    let end = first;
    for (const most = Math.max(last, Math.ceil((from + more) / BLOCK)); end < Math.min(most, here.length) && !here[end]; end++);
    return [first * BLOCK, Math.min(end * BLOCK, size)];
  }
  keep(pack, from, bytes) {
    const held = this.packs[pack];
    held.bytes ??= new Uint8Array(held.size);
    held.bytes.set(bytes, from);
    held.here.fill(1, from / BLOCK, Math.ceil((from + bytes.length) / BLOCK));
    this.fetched += bytes.length;
  }
  part(pack, from, until) { return this.packs[pack].bytes.subarray(from, until); }
  /** A stretch of a pack, now: the machine stands still until it is here. */
  now(pack, from, until) {
    for (let gap, tries = 0; (gap = this.missing(pack, from, until, along)); ) {
      try {
        const ask = new XMLHttpRequest(), since = performance.now();
        ask.open("GET", spelt(this.url(pack), this.packs[pack].spelling + tries), false);
        ask.responseType = "arraybuffer";
        // What a piece should take, with much to spare, and twice that each time it is asked for again.
        ask.timeout = Math.min(2000 + (pace ? (gap[1] - gap[0]) / pace * 5000 : 5000), 20000) * 2 ** tries;
        ask.setRequestHeader("range", `bytes=${gap[0]}-${gap[1] - 1}`);
        ask.send();
        this.asked++;
        if (ask.status !== 206 && ask.status !== 200) throw new Error(`the server answers ${ask.status}`);
        const bytes = new Uint8Array(ask.response);
        measured(bytes.length, performance.now() - since);
        this.keep(pack, ask.status === 206 ? gap[0] : 0, bytes);
        this.packs[pack].spelling += tries;
        tries = 0;
      } catch (error) {
        went(this.packs[pack].digest.slice(0, 12), "piece lost", error.message);
        if (++tries === 6) throw new Error(`a piece of the machine does not come: ${error.message}`);
      }
    }
    return this.part(pack, from, until);
  }
  /** The same, without holding anything up. */
  async soon(pack, from, until) {
    for (let gap; (gap = this.missing(pack, from, until)); ) {
      const answer = await fetch(this.url(pack), { headers: { range: `bytes=${gap[0]}-${gap[1] - 1}` } });
      if (!answer.ok) throw new Error(`${this.url(pack)}: the server answers ${answer.status}`);
      const bytes = new Uint8Array(await answer.arrayBuffer());
      // Some of it may have come in another way meanwhile.
      if (answer.status === 200) this.keep(pack, 0, bytes);
      else if (this.missing(pack, gap[0], gap[1])) this.keep(pack, gap[0], bytes);
    }
  }
}

/** How long a file may stand still before it is asked for anew: a line can lose an answer without anyone being told. */
const STILL = 4000;
/** All of a file. `came` is told what is here of it each time more comes, as a list of parts, and how much that is. */
const got = async (url, came, tries = 5) => {
  const stops = new AbortController();
  let still = 0;
  const comes = () => { clearTimeout(still); still = setTimeout(() => stops.abort(), STILL * 2 ** (5 - tries)); };
  comes();
  const called = url.split("/").pop().slice(0, 12);
  went(called, "asked");
  try {
    const answer = await fetch(spelt(url, 5 - tries), { signal: stops.signal });
    went(called, "answers", answer.status);
    if (!answer.ok) throw Object.assign(new Error(answer.status === 404 ? "there is no such machine here" : `${url}: the server answers ${answer.status}`), { is: answer.status });
    const parts = [], since = performance.now();
    let size = 0;
    for (const reader = answer.body.getReader(); ;) {
      const { done, value } = await reader.read();
      if (done) break;
      comes();
      parts.push(value);
      size += value.length;
      came?.(parts, size);
    }
    measured(size, performance.now() - since);
    went(called, "here", size);
    return joined(parts);
  } catch (error) {
    went(called, "lost", stops.signal.aborted ? "stood still" : error.message);
    // A host that knows no numbers for letters has nothing at the other spelling.
    if (tries <= 1 || (error.is >= 400 && error.is < 500 && tries % 2)) throw stops.signal.aborted ? new Error(`${url} does not come`) : error;
    clearTimeout(still);
    await new Promise((done) => setTimeout(done, stops.signal.aborted || error.is === 404 ? 0 : 500));
    return got(url, came, tries - 1);
  } finally { clearTimeout(still); }
};
const joined = (parts) => {
  if (parts.length === 1) return parts[0];
  const whole = new Uint8Array(parts.reduce((size, part) => size + part.length, 0));
  parts.reduce((at, part) => (whole.set(part, at), at + part.length), 0);
  return whole;
};
/** A program of the page's, which lies here pressed with gzip. No server has to know that: it is unpressed here. */
const program = async (name) => {
  const pressed = await got(new URL(name, import.meta.url).href);
  return new Response(new Response(pressed).body.pipeThrough(new DecompressionStream("gzip")), { headers: { "content-type": "application/wasm" } });
};

// --- the machine -----------------------------------------------------------------------------------------------------

let machine, inside, packs, brought = 0, off = false, touched = [];
/// Whether anything that was run in the machine has written something yet.
let spoke = false;
const failed = (error) => { off = true; say("failed", { why: error.message, where: error.stack }); };
const runs = new Map(), tunnels = new Map();

// Everything is asked for at once, before the machine's name is known, and what needs something else begins as soon as that is here.
const code = program("machine.z"), reading = program("page.z").then((answer) => WebAssembly.instantiateStreaming(answer, {})).then(({ instance }) => new Reader(instance.exports));
code.catch(() => {});
reading.catch(() => {});

async function open({ base, name, key, sparing }) {
  let reader, front = null, ahead = [];
  const begins = (parts) => {
    if (front || !reader || !(front = reader.open(key, joined(parts)))) return;
    const { head, parts: held } = front;
    say("bill", { head, parts: held });
    // One after another: the second is for what comes after the first look, and must not slow the first down.
    ahead = (head.first ?? []).map(({ pack }) => ({ size: pack.size, url: `${base}/packs/${pack.digest}` }));
    if (ahead.length) {
      ahead[0].here = got(ahead[0].url, (_, size) => say("comes", { size, of: ahead[0].size }));
      ahead[0].here.catch(() => {});
    }
  };
  const kept = [];
  const billing = got(`${base}/${name}.bill`, (parts) => { kept.splice(0, kept.length, ...parts); begins(kept); });
  billing.catch(() => {});
  reader = await reading;
  if (kept.length) begins(kept);
  const bill = await billing;
  begins([bill]);
  if (!front) throw new Error("the bill is cut short");
  reader.rest(bill.subarray(front.size));
  const { head, parts } = front;
  packs = new Packs(base, head.packs);
  const of = (kind) => parts.map((part, index) => ({ ...part, index })).filter((part) => part.kind === kind);
  const [memory] = of("memory"), [saved] = of("state"), [assets] = of("assets");
  if (head.machine.cpus > 1) throw new Error(`this machine has ${head.machine.cpus} processors, and this page can run one with one alone so far`);

  // Which pieces each part has, and where they lie.
  const laid = [memory, assets, ...of("disk")].map((part) => ({ size: 0, name: "", index: -1, ...part, at: new Map() }));
  for (const part of laid) {
    if (part.index < 0) continue;
    const numbers = reader.pieces(part.index);
    for (let i = 0; i < numbers.length; i += 4) part.at.set(numbers[i], [numbers[i + 1], numbers[i + 2], numbers[i + 3]]);
  }
  const state = new Uint8Array(saved.size), pieces = ahead.length ? [] : reader.pieces(saved.index);
  for (let i = 0; i < pieces.length; i += 4) {
    const [at, pack, from, size] = pieces.subarray(i, i + 4);
    await packs.soon(pack, from, from + size);
    state.set(reader.piece(saved.index, at, packs.now(pack, from, from + size)), at * PIECE);
  }

  went("bill read");
  machine = await make({
    instantiateWasm: (imports, done) => {
      WebAssembly.instantiateStreaming(code, imports).then(({ instance, module }) => done(instance, module), failed);
      return {};
    },
    stood: 0,
    piece: (part, at, into) => {
      const since = performance.now(), [pack, from, size] = laid[part].at.get(at);
      machine.HEAPU8.set(reader.piece(laid[part].index, at, packs.now(pack, from, from + size)), into);
      machine.stood += performance.now() - since;
      brought++;
      touched.push(part, at);
    },
    said: (bytes) => say("console", { bytes }),
    note: (words) => say("note", { words }),
    stream: (port, what, bytes) => inside.heard(port, what, bytes),
  });
  const hand = (bytes, does) => {
    const at = machine._ferry_room(bytes.length);
    machine.HEAPU8.set(bytes, at);
    const answer = does(at, bytes.length);
    machine._ferry_free(at);
    return answer;
  };
  laid.forEach((part, number) => {
    const fits = hand(encoder.encode(part.name || " "), (at) => machine._ferry_part(part.size, at, part.name.length));
    if (!fits) throw new Error("this browser has no room for a machine as large as this");
    for (const at of part.at.keys()) machine._ferry_missing(number, at);
  });
  const numbers = new Map(laid.map((part, number) => [part.index, number]));
  const give = async (which) => {
    const sealed = await ahead[which].here, room = machine._ferry_room(PAGE);
    packs.fetched += sealed.length;
    let given = 0;
    for (const { part, page, bytes } of reader.first(which, sealed)) {
      if (part === saved.index) { state.set(bytes.subarray(0, state.length - page * PAGE), page * PAGE); continue; }
      const number = numbers.get(part);
      machine.HEAPU8.set(bytes, room);
      if (machine._ferry_give(number, page, room)) given++;
      touched.push(number, page >> 4);
    }
    machine._ferry_free(room);
    went("pages given ahead", given);
  };
  went("made");
  if (ahead.length) await give(0);
  machine.HEAPU8.set(state, machine._ferry_state(state.length));
  if (!machine._ferry_start()) throw new Error("the machine's state cannot be read");
  inside = new Inside({
    open: (port, to) => { machine._ferry_connect(port, to); wake(); },
    send: (port, bytes) => { hand(bytes, (at, size) => machine._ferry_send(port, at, size)); wake(); },
    close: (port) => { machine._ferry_close(port); wake(); },
  });
  went("runs");
  say("runs", { pieces: laid.map((part) => [...part.at.keys()]), sizes: laid.map((part) => part.size) });
  loop();
  // What was touched later, when the machine was tried at its push, comes once it has had its first look around: until
  // then the line is for what it waits for.
  for (let quiet = 0, tries = 0; quiet < 3 && tries < 200; tries++) {
    const count = machine._ferry_count();
    await new Promise((done) => setTimeout(done, 100));
    quiet = spoke && machine._ferry_count() - count < 3e6 ? quiet + 1 : 0;
  }
  const later = (async () => {
    for (let which = 1; which < ahead.length && !off; which++) {
      ahead[which].here = got(ahead[which].url);
      await give(which);
    }
  })().catch((error) => went("the second look", error.message));
  // Nobody has to wait for it: what is missing comes piece by piece.
  await Promise.race([later, new Promise((done) => setTimeout(done, 5000))]);
  say("settled");
  await later;
  // Then the rest, so that nothing holds the machine up any more, when the line is fast and the machine not too large.
  // Not from a place that shows one machine to everyone: that would pay for all of it with every visitor.
  if (sparing || pace < FAST || packs.whole > MOST || navigator.connection?.saveData) return;
  for (let pack = 0; pack < packs.packs.length && !off; pack++)
    for (let from = 0; from < packs.packs[pack].size && !off; from += 1 << 20)
      await packs.soon(pack, from, Math.min(from + (1 << 20), packs.packs[pack].size)).catch(() => { pack = Infinity; });
}

// A turn right away costs nothing with a channel, where a timer would wait some milliseconds each time.
const turn = new MessageChannel();
let rests = 0, busy = 0, turning = false;
const soon = () => { if (!turning) { turning = true; turn.port2.postMessage(0); } };
turn.port1.onmessage = () => { turning = false; loop(); };

function loop() {
  clearTimeout(rests);
  if (off) return;
  try {
    const since = performance.now() - machine.stood, rest = machine._ferry_run(12);
    busy += performance.now() - machine.stood - since;
    if (rest < 0) { off = true; say("off"); return; }
    if (rest > 1) rests = setTimeout(loop, rest);
    else soon();
  } catch (error) { failed(error); }
}
/** Something was put into the machine: it does not go on sleeping. */
const wake = () => { if (!off && machine) { clearTimeout(rests); soon(); } };

let last = { at: 0, count: 0, busy: 0 };
setInterval(() => {
  if (!machine || off) return;
  const at = performance.now(), count = machine._ferry_count();
  say("goes", {
    speed: (count - last.count) / 1000 / Math.max(busy - last.busy, 0.001), works: (busy - last.busy) / (at - last.at),
    brought: brought * PIECE, fetched: packs.fetched, asked: packs.asked, touched,
  });
  touched = [];
  last = { at, count, busy };
}, 500);

const does = {
  open: (order) => open(order).catch(failed),
  typed: ({ bytes }) => bytes.forEach((byte) => machine._ferry_typed(byte)),
  run: async ({ id, command, terminal, env }) => {
    const run = await inside.run(command, {
      terminal, env,
      says: (bytes, errors) => { spoke = true; say("wrote", { id, bytes: bytes.slice(), errors }); },
      ends: (how) => { runs.delete(id); say("ended", { id, how }); },
    });
    runs.set(id, run);
  },
  type: ({ id, bytes }) => runs.get(id)?.type(bytes),
  resize: ({ id, terminal }) => runs.get(id)?.resize(terminal),
  stop: ({ id }) => runs.get(id)?.stop(),
  tunnel: async ({ id, port }) => {
    const tunnel = await inside.tunnel(port, {
      says: (bytes) => say("came", { id, bytes: bytes.slice() }),
      ends: (answered) => { tunnels.delete(id); say("closed", { id, answered }); },
    });
    tunnels.set(id, tunnel);
    say("tunnel", { id });
  },
  send: ({ id, bytes }) => tunnels.get(id)?.send(bytes),
  hang: ({ id }) => { tunnels.get(id)?.stop(); tunnels.delete(id); },
};
onmessage = ({ data }) => { does[data.does]?.(data); if (data.does !== "open") wake(); };
