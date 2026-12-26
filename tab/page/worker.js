// The machine lives here, in a worker of the page: its processor and devices, the pieces it is made of, and the way
// into it. The page only shows what this says.
import make from "./machine.js";
import { Inside } from "./inside.js";

const PIECE = 65536, PAGE = 4096;
/// Packs are fetched in blocks of this size.
const BLOCK = 32 << 10;
/// The line, as far as it was seen: the bytes it brings in a second, and the milliseconds until an answer begins.
const line = { pace: 0, wait: 200 };
/// When one piece of a pack is needed, what lies beside it is often needed next. This much comes with it: what the line
/// brings in a tenth of a second, within bounds.
let along = 128 << 10;
const measured = (url, bytes, waited, milliseconds) => {
  // What the browser had kept says nothing of the line, and would make everything asked for next seem late.
  const seen = performance.getEntriesByName(url).at(-1);
  performance.clearResourceTimings?.();
  if (seen && seen.transferSize === 0 && seen.encodedBodySize > 0) return;
  line.wait = (line.wait + waited) / 2;
  if (bytes < 1 << 16) return;
  const pace = bytes / Math.max(milliseconds, 1) * 1000;
  line.pace = line.pace ? (line.pace + pace) / 2 : pace;
  along = Math.min(Math.max(line.pace / 10, 32 << 10), 1 << 20);
};
/// On a line of at least so many bytes a second the rest of a machine of at most this size comes by itself.
const FAST = 1 << 20, MOST = 256 << 20;
const encoder = new TextEncoder(), decoder = new TextDecoder();
const say = (what, more = {}, moved = []) => postMessage({ what, ...more }, moved);
/** What happened when, since the page was asked for, for whoever has to find out why a visit was slow. */
const went = (...words) => say("went", { words: [Math.round(performance.timeOrigin + performance.now()), ...words] });
went("here");

/** The same host by its full name, with the dot at its end. To a browser that is another host, to which it opens another
 *  connection. All requests to one host share one, and when packets are lost on it, it falls silent for longer each time:
 *  whoever asks again over it waits as well. Only hosts that are known to answer to that name. */
const apart = (url) => url.replace(/^(https:\/\/[^/:]+\.(?:github\.io|test))\//, "$1./");
/** The address to ask at, by how often it was asked before: by both names of the host in turn. A host's cache can also be
 *  stuck on a file it is only just getting, and then everyone who asks for it waits, for up to a minute. Later tries
 *  therefore write one letter of the name as its number: the same file to the host, and another one to its cache. */
const way = (url, tries) => {
  const other = apart(url), hosts = other === url ? 1 : 2, from = tries % hosts ? other : url, turn = Math.floor(tries / hosts);
  if (turn % 2 === 0) return from;
  const at = from.lastIndexOf("/") + 1 + (turn >> 1) % 8;
  return `${from.slice(0, at)}%${from.charCodeAt(at).toString(16)}${from.slice(at + 1)}`;
};
/// Which way worked last: whatever is asked for next begins there.
let works = 0;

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
    this.packs = packs.map(({ digest, size }) => ({ digest, size, bytes: null, here: new Uint8Array(Math.ceil(size / BLOCK)) }));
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
  /** A stretch of a pack, now: the machine stands still until it is here. The page says so to whoever waits, and offers to
   *  begin anew; here it is asked for until it comes. */
  now(pack, from, until) {
    if (!this.missing(pack, from, until)) return this.part(pack, from, until);
    say("waits", { for: "piece" });
    for (let gap, tries = 0; (gap = this.missing(pack, from, until, tries ? 0 : along)); ) {
      const url = way(this.url(pack), works + tries), since = performance.now(), size = gap[1] - gap[0];
      try {
        const ask = new XMLHttpRequest();
        ask.open("GET", url, false);
        ask.responseType = "arraybuffer";
        // What it should take, with some to spare. The next try goes another way, so it need not be late to be sure.
        ask.timeout = Math.min(1000 + 4 * line.wait + size / (line.pace || 100e3) * 3000, 8000) * 1.5 ** Math.min(tries >> 1, 3);
        ask.setRequestHeader("range", `bytes=${gap[0]}-${gap[1] - 1}`);
        ask.send();
        this.asked++;
        if (ask.status !== 206 && ask.status !== 200) throw new Error(`the server answers ${ask.status}`);
        const bytes = new Uint8Array(ask.response), took = performance.now() - since;
        if (ask.status === 206 && bytes.length !== size) throw new Error("a part of it is missing");
        measured(url, bytes.length, Math.min(took, line.wait), took);
        this.keep(pack, ask.status === 206 ? gap[0] : 0, bytes);
        works += tries;
        tries = 0;
      } catch (error) {
        went(this.packs[pack].digest.slice(0, 12), "piece lost", error.message.slice(0, 60), "way", (works + tries) % 4, "bytes", size, "after", Math.round(performance.now() - since));
        // Quick refusals must not become a flood of requests.
        if (performance.now() - since < 300 && tries > 3) hold(Math.min(200 * tries, 3000));
        tries++;
      }
    }
    say("waits", {});
    return this.part(pack, from, until);
  }
  /** The same, without holding anything up. */
  async soon(pack, from, until) {
    for (let gap; (gap = this.missing(pack, from, until)); ) {
      const answer = await fetch(this.url(pack), { headers: { range: `bytes=${gap[0]}-${gap[1] - 1}` }, signal: AbortSignal.timeout(15000) });
      if (!answer.ok) throw new Error(`${this.url(pack)}: the server answers ${answer.status}`);
      const bytes = new Uint8Array(await answer.arrayBuffer());
      // Some of it may have come in another way meanwhile.
      if (answer.status === 200) this.keep(pack, 0, bytes);
      else if (this.missing(pack, gap[0], gap[1])) this.keep(pack, gap[0], bytes);
    }
  }
}

/** Stands still for so long, as the machine does while it waits. */
const hold = (milliseconds) => { for (const end = performance.now() + milliseconds; performance.now() < end; ); };

/** All of a file, of `size` bytes where that is known. What has come is kept: a request that stands still is joined by
 *  another over the other connection that goes on from there, and on a slow line two fetch it from the start, each its
 *  own part. `came` is told the bytes that are here from the beginning on, and how many there are in all. */
const got = (url, came, size = 0) => new Promise((done, gives) => {
  const called = url.split("/").pop().slice(0, 12), began = performance.now(), legs = new Set(), hosts = apart(url) === url ? 1 : 2, first = works;
  let bytes = new Uint8Array(size || 1 << 16), here = [], tries = 0, still = 0, last = began, over = false, answered = 0, later = 0, told = 0;
  const all = () => here.reduce((sum, [from, until]) => sum + until - from, 0);
  const keep = (from, some) => {
    const until = from + some.length;
    if (until > bytes.length) { const more = new Uint8Array(Math.max(until, bytes.length * 2)); more.set(bytes); bytes = more; }
    bytes.set(some, from);
    const [apart_, touching] = [here.filter(([a, b]) => b < from || a > until), here.filter(([a, b]) => b >= from && a <= until)];
    here = [...apart_, [Math.min(from, ...touching.map(([a]) => a)), Math.max(until, ...touching.map(([, b]) => b))]].sort(([a], [b]) => a - b);
  };
  /** What is missing, as stretches; the last one is open while nobody knows how long the file is. */
  const gaps = () => {
    const list = [];
    let at = 0;
    for (const [from, until] of here) { if (from > at) list.push([at, from]); at = until; }
    if (!size || at < size) list.push([at, size]);
    return list;
  };
  const ends = (error) => {
    if (over) return;
    over = true;
    clearInterval(watch);
    clearTimeout(later);
    for (const leg of legs) leg.stops.abort();
    if (error) { went(called, "gone", error.message); return gives(error); }
    went(called, "here", size, "tries", tries);
    done(bytes.subarray(0, size));
  };
  const begin = (from, until) => {
    const mine = first + tries++, leg = { at: from, stops: new AbortController(), last: performance.now() }, asked = performance.now(), where = way(url, mine);
    legs.add(leg);
    went(called, "asked", "way", mine % 4, "from", from);
    (async () => {
      const answer = await fetch(where, { signal: leg.stops.signal, credentials: mine % hosts ? "omit" : "same-origin", headers: from || until ? { range: `bytes=${from}-${until ? until - 1 : ""}` } : {} });
      const waited = performance.now() - asked;
      if (!answer.ok) throw Object.assign(new Error(answer.status === 404 ? "there is no such machine here" : `${url}: the server answers ${answer.status}`), { is: answer.status });
      if (answer.status === 200) leg.at = 0;
      const length = answer.headers.get("content-encoding") ? 0 : +answer.headers.get("content-length");
      if (answer.status === 200 && size && length && length !== size) throw new Error("another file came");
      if (!size && length && (answer.status === 200 || !until)) size = leg.at + length;
      answered ||= waited;
      for (const reader = answer.body.getReader(); !over; ) {
        const { done: end, value } = await reader.read();
        if (end) break;
        keep(leg.at, value);
        leg.at += value.length;
        leg.last = last = performance.now();
        still = 0;
        works = mine;
        if (last - told > 200) { told = last; say("byte"); }
        came?.(here[0][0] === 0 ? bytes.subarray(0, here[0][1]) : bytes.subarray(0, 0), all());
        // Another has what comes next.
        if (here.some(([a, b]) => a <= leg.at && b > leg.at)) leg.stops.abort();
        if (size && all() >= size) {
          legs.delete(leg);
          ends();
          // How it came is known a moment after its end.
          const took = last - asked, came_ = leg.at - from;
          await reader.read().catch(() => {});
          setTimeout(measured, 50, where, came_, waited, took);
        }
      }
      if (!size && !over) { size = leg.at; ends(); }
    })().catch((error) => {
      if (over || leg.stops.signal.aborted) return;
      went(called, "lost", error.message.slice(0, 60), "way", mine % 4);
      // Only the plain address knows whether there is such a file.
      if ([403, 404, 410].includes(error.is) && way(url, mine) === url) ends(error);
      still++;
    }).finally(() => {
      legs.delete(leg);
      if (!over && !legs.size) { clearTimeout(later); later = setTimeout(next, Math.min(150 * 2 ** Math.min(still, 5), 4000)); }
    });
  };
  /** Where the next one goes on: the first gap that nobody works on, else the middle of the largest. */
  const next = () => {
    if (over) return;
    const list = gaps(), idle = list.find(([from]) => ![...legs].some((leg) => leg.at === from && performance.now() - leg.last < 1000));
    if (idle) return begin(...idle);
    const [from, until] = list.reduce((most, one) => (one[1] - one[0] > most[1] - most[0] ? one : most));
    if (until - from > 128 << 10) begin(from + ((until - from) >> 16 << 15), until);
  };
  const watch = setInterval(() => {
    const now = performance.now(), quiet = now - last, most = Math.min((1000 + 4 * line.wait) * 1.5 ** still, 8000);
    if (quiet > most) {
      still++;
      last = now;
      went(called, "stands still", Math.round(quiet));
      if (legs.size > 2) { const oldest = [...legs].reduce((a, b) => (a.last < b.last ? a : b)); oldest.stops.abort(); legs.delete(oldest); }
      next();
    } else if (hosts > 1 && legs.size === 1 && size && now - began > 2000 && (size - all()) / Math.max(all(), 1) * (now - began) > 1500) next();
  }, 250);
  begin(0, 0);
});
/** A program of the page's, which lies here pressed with gzip. No server has to know that: it is unpressed here. */
const program = async (name) => {
  const pressed = await got(new URL(name, import.meta.url.replace(/\?.*/, "")).href);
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
  const begins = (bytes) => {
    if (front || !reader || !bytes.length || !(front = reader.open(key, bytes))) return;
    const { head, parts: held } = front;
    say("bill", { head, parts: held });
    // One after another: the second is for what comes after the first look, and must not slow the first down.
    ahead = (head.first ?? []).map(({ pack }) => ({ size: pack.size, url: `${base}/packs/${pack.digest}` }));
    if (ahead.length) {
      ahead[0].here = got(ahead[0].url, (_, size) => say("comes", { size, of: ahead[0].size }), ahead[0].size);
      ahead[0].here.catch(() => {});
    }
  };
  let kept = new Uint8Array(0);
  const billing = got(`${base}/${name}.bill`, (bytes) => { kept = bytes; begins(kept); });
  billing.catch(() => {});
  reader = await reading;
  begins(kept);
  const bill = await billing;
  begins(bill);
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
    await packs.soon(pack, from, from + size).catch(() => {});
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
      ahead[which].here = got(ahead[which].url, null, ahead[which].size);
      await give(which);
    }
  })().catch((error) => went("the second look", error.message));
  // Nobody has to wait for it: what is missing comes piece by piece.
  await Promise.race([later, new Promise((done) => setTimeout(done, 5000))]);
  say("settled");
  await later;
  // Then the rest, so that nothing holds the machine up any more, when the line is fast and the machine not too large.
  // Not from a place that shows one machine to everyone: that would pay for all of it with every visitor.
  if (sparing || line.pace < FAST || packs.whole > MOST || navigator.connection?.saveData) return;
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
