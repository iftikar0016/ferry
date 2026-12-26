// The page: it shows what the worker says and hands on what is typed. The key of the machine is in the part of the
// address behind the #, which the browser sends to nobody.
import { Terminal } from "./terminal.js";

const $ = (id) => document.getElementById(id);
const base = new URL(".", location.href).href.replace(/\/$/, "");
const encoder = new TextEncoder(), decoder = new TextDecoder();
const mib = (bytes) => (bytes < 10 << 20 ? (bytes / 1048576).toFixed(1) : Math.round(bytes / 1048576).toLocaleString("en")) + " MiB";
const node = (tag, more = {}, ...children) => { const made = Object.assign(document.createElement(tag), more); made.append(...children); return made; };

// --- whether this browser can --------------------------------------------------------------------------------------

/** What the machine's processor is built with, each as the smallest program that uses it. */
const NEEDS = {
  "tail calls": [1, 4, 1, 0x60, 0, 0, 3, 2, 1, 0, 10, 6, 1, 4, 0, 0x12, 0, 11],
  "vector instructions": [1, 5, 1, 0x60, 0, 1, 0x7b, 3, 2, 1, 0, 10, 10, 1, 8, 0, 0x41, 0, 0xfd, 15, 0xfd, 98, 11],
  "exceptions": [1, 4, 1, 0x60, 0, 0, 3, 2, 1, 0, 10, 8, 1, 6, 0, 6, 0x40, 0x19, 11, 11],
};
function lacks() {
  if (typeof WebAssembly !== "object") return ["WebAssembly"];
  const lacks = Object.entries(NEEDS).filter(([, code]) => !WebAssembly.validate(new Uint8Array([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0, ...code]))).map(([what]) => `WebAssembly's ${what}`);
  if (typeof DecompressionStream !== "function") lacks.push("unpacking gzip");
  let modules = false;
  try { new Worker("data:text/javascript,", { get type() { modules = true; } }).terminate(); } catch { /* only the question counted */ }
  if (!modules) lacks.push("workers made of modules");
  return lacks;
}
const lacking = lacks();

/// Whether this visit was begun anew by the button: then what came of it before may lie aside.
const anewed = !!sessionStorage.anew;
delete sessionStorage.anew;

/** The worker, which is begun anew when one of its files is lost on the way: then it never says that it is here. */
let worker = { postMessage() {} }, here = false, opens = null;
function begin(tries = 0) {
  const again = (why) => {
    clearTimeout(late);
    if (here || one !== worker) return;
    one.terminate();
    if (tries === 12) return heard.failed({ why: "The page's own files do not come. It may help to wait a moment first.", title: "Your connection broke off" });
    notes.push(["another worker", Math.round(performance.now())]);
    kept(`worker.js?${tries + 1}`, "machine.js", "inside.js").then(() => begin(tries + 1));
  };
  const one = worker = new Worker(new URL(`worker.js${tries ? `?${tries}` : ""}`, import.meta.url), { type: "module", name: anewed ? "again" : "" });
  const late = setTimeout(again, Math.min(6000 * (tries + 1), 30000), "The page's own code does not come.");
  one.onmessage = ({ data }) => { here = true; clearTimeout(late); heard[data.what]?.(data); };
  one.onerror = (event) => { if (here) heard.failed({ why: event.message || "The page's own code failed." }); else setTimeout(again, 300, event.message || "The page's own code did not load."); };
  if (opens) one.postMessage(opens);
}
/** Has the browser keep these files of the page, asked for in both ways it has to this host, so that they are there when a
 *  program asks for them. */
const kept = (...files) => Promise.race([Promise.allSettled(files.map((file) => Promise.any(["same-origin", "omit"].map((credentials) => fetch(file, { cache: "reload", credentials }).then((answer) => answer.ok ? answer.text() : Promise.reject()))))), new Promise((is) => setTimeout(is, 8000))]);
const order = (does, more = {}, moved = []) => {
  if (does === "open") opens = { does, ...more };
  worker.postMessage({ does, ...more }, moved);
};
let next = 1;
const runs = new Map(), tunnels = new Map();

// --- what there is to look at ----------------------------------------------------------------------------------------

const views = [];
function view(title, element, { closes } = {}) {
  const one = { element: node("div", { className: "view", role: "tabpanel" }, element), closes };
  one.tab = node("button", { type: "button", role: "tab", onclick: () => look(one) }, title);
  if (closes) one.tab.append(node("span", { textContent: " ×", title: "Close", onclick: (event) => { event.stopPropagation(); shut(one); } }));
  views.push(one);
  $("views").append(one.element);
  $("tabs").insertBefore(one.tab, $("tabs").querySelector(".more"));
  look(one);
  return one;
}
function look(at) {
  for (const one of views) { one.element.hidden = one !== at; one.tab.setAttribute("aria-selected", one === at); }
  at.focus?.();
}
function shut(one) {
  one.closes?.();
  one.element.remove();
  one.tab.remove();
  views.splice(views.indexOf(one), 1);
  if (views.length) look(views.at(-1));
}
function message(title, text, bad, again) {
  return node("div", { className: `message${bad ? " bad" : ""}` }, node("h2", { textContent: title }), node("p", { textContent: text }), ...(again ? [fresh()] : []));
}

// --- what is waited for ----------------------------------------------------------------------------------------------

/** What a visitor waits for: the start, sites that have not answered yet, and a piece the machine stands still for. `byte`
 *  is when something last came over the line. */
const waits = { start: true, sites: new Set(), piece: 0, byte: performance.now(), came: 0, of: 0, stood: 0, words: "" };
const LINE = "Your connection is slow, still fetching…";
/** Says what is waited for, wherever nothing else is to be seen. After half a minute without a byte it offers to begin anew. */
function tell() {
  const now = performance.now(), box = $("waits"), site = views.find((one) => !one.element.hidden && waits.sites.has(one));
  const piece = waits.piece ? now - waits.piece : 0, open = waits.start || !!site;
  // Many short waits one after another are a slow line as well.
  waits.stood += ((piece ? 1 : 0) - waits.stood) * 0.08;
  const asks = piece > 0 || !!waits.more || (waits.start && (!waits.of || waits.came < waits.of));
  const slow = piece > 1500 || (asks && open && now > 3000 && (waits.start || waits.stood > 0.4)), quiet = asks ? now - Math.max(waits.byte, waits.shown ?? 0) : 0;
  let words = "";
  if (slow) words = `${LINE}${waits.start && waits.of && waits.came < waits.of ? ` ${mib(waits.came)} of ${mib(waits.of)}` : ""}${quiet > 8000 ? ` Nothing has come for ${Math.round(quiet / 1000)} seconds.` : ""}`;
  else if (waits.start) words = waits.of && waits.came >= waits.of ? "The machine is here. Opening a shell in it…" : "Fetching the machine…";
  else if (site) words = "The machine is preparing its page…";
  else if (waits.more && now - waits.more.since > 1500) words = `Your connection is slow, still fetching what its programs need first… ${mib(waits.more.size)} of ${mib(waits.more.of)}`;
  const again = quiet > 30000;
  box.hidden = !words;
  box.className = open ? "alone" : "";
  if (words !== waits.words) $("waiting").textContent = waits.words = words;
  $("again").hidden = !again;
}
/** A button that begins the visit anew. What the browser has kept need not be fetched again. */
const fresh = () => node("button", { type: "button", className: "again", textContent: "Try again", onclick: (event) => window.anew(event.target) });
setInterval(tell, 200);
document.addEventListener("visibilitychange", () => { waits.shown = performance.now(); });

/** The shell that opened by itself. */
let first;

/** A shell inside the machine, through virtax's own way in. */
function shell() {
  const id = next++, box = node("div");
  let size = { columns: 80, rows: 24 }, begun = false;
  const one = view(`Shell ${id}`, box, { closes: () => order("stop", { id }) });
  const terminal = new Terminal(box, {
    label: "Shell in the machine",
    typed: (bytes) => order("type", { id, bytes }),
    resized: (to) => { size = to; if (begun) order("resize", { id, terminal: to }); },
  });
  one.focus = () => terminal.focus();
  runs.set(id, {
    wrote: (bytes) => { waits.start = false; terminal.write(bytes); },
    ended: (how) => {
      waits.start = false;
      if (how === null) terminal.write(encoder.encode("\r\n\x1b[2mThe machine did not answer. Has it no shell? The console may tell.\x1b[0m\r\n"));
      else terminal.write(encoder.encode(`\r\n\x1b[2mThe shell has ended (${how}).\x1b[0m\r\n`));
    },
  });
  begun = true;
  one.types = (text) => { look(one); order("type", { id, bytes: encoder.encode(text) }); };
  first ??= one;
  order("run", { id, terminal: size, env: { TERM: "xterm-256color" }, command: ["/bin/sh", "-c", "cd ~ 2>/dev/null; if command -v bash >/dev/null; then exec bash -il; else exec sh -il; fi"] });
  terminal.focus();
}

/** The whole of what a command writes. */
const output = (command) => new Promise((done) => {
  const id = next++;
  const said = [[], []], words = (parts) => { const all = new TextDecoder(); return parts.map((part) => all.decode(part, { stream: true })).join("") + all.decode(); };
  runs.set(id, { wrote: (bytes, errors) => said[+errors].push(bytes), ended: (how) => done({ how, text: words(said[0]), errors: words(said[1]) }) });
  order("run", { id, command });
});

// --- web servers inside the machine ----------------------------------------------------------------------------------

/** One request to a port inside the machine, as the service worker asks for it. */
const asks = [], notes = [], wanted = [];
async function ask({ port, method, path, headers, body }) {
  const id = next++, notes = [Math.round(performance.now()), id, path, "asked"];
  asks.push(notes);
  let kept = new Uint8Array(0), over = false, wakes = null;
  const joined = (a, b) => { const whole = new Uint8Array(a.length + b.length); whole.set(a); whole.set(b, a.length); return whole; };
  await new Promise((stands) => {
    tunnels.set(id, {
      stands,
      came: (bytes) => { kept = joined(kept, bytes); wakes?.(); },
      closed: () => { over = true; stands(); wakes?.(); },
    });
    order("tunnel", { id, port });
  });
  notes.push("stands", Math.round(performance.now()));
  const more = () => new Promise((wake) => { wakes = wake; if (over) wake(); });
  const head = [`${method} ${path} HTTP/1.1`, `host: localhost:${port}`, "connection: close", ...headers.filter(([name]) => !/^(host|connection|accept-encoding|content-length|origin|referer|sec-|upgrade-insecure)/i.test(name)).map(([name, value]) => `${name}: ${value}`)];
  if (body?.length) head.push(`content-length: ${body.length}`);
  order("send", { id, bytes: encoder.encode(head.join("\r\n") + "\r\n\r\n") });
  if (body?.length) order("send", { id, bytes: body });
  const line = (from) => { for (let i = from; i + 1 < kept.length; i++) if (kept[i] === 13 && kept[i + 1] === 10) return i; return -1; };
  const until = async (size) => { while (kept.length < size && !over) await more(); return kept.length >= size; };

  let ends = -1;
  while (true) {
    for (let i = 0; i + 3 < kept.length; i++) if (kept[i] === 13 && kept[i + 1] === 10 && kept[i + 2] === 13 && kept[i + 3] === 10) { ends = i; break; }
    if (ends >= 0) break;
    if (over) return { status: 502, headers: [["content-type", "text/plain; charset=utf-8"]], body: encoder.encode(`Nothing answers on port ${port} in the machine.`) };
    await more();
  }
  const [first, ...lines] = decoder.decode(kept.subarray(0, ends)).split("\r\n");
  const answered = lines.map((text) => [text.slice(0, text.indexOf(":")).trim().toLowerCase(), text.slice(text.indexOf(":") + 1).trim()]);
  const said = (name) => answered.find(([one]) => one === name)?.[1];
  kept = kept.slice(ends + 4);
  let whole = new Uint8Array(0);
  const status = parseInt(first.split(" ")[1], 10);
  if (method !== "HEAD" && status !== 204 && status !== 304) {
    if (/chunked/i.test(said("transfer-encoding") ?? "")) {
      while (true) {
        let end;
        while ((end = line(0)) < 0 && !over) await more();
        if (end < 0) break;
        const size = parseInt(decoder.decode(kept.subarray(0, end)), 16);
        if (!size || !(await until(end + 2 + size + 2))) break;
        whole = joined(whole, kept.subarray(end + 2, end + 2 + size));
        kept = kept.slice(end + 4 + size);
      }
    } else {
      const size = said("content-length");
      if (size !== undefined) { await until(+size); whole = kept.slice(0, +size); }
      else { while (!over) await more(); whole = kept; }
    }
  }
  notes.push("answered", status, whole.length, Math.round(performance.now()));
  order("hang", { id });
  tunnels.delete(id);
  return { status, headers: answered.filter(([name]) => !/^(connection|transfer-encoding|content-length|content-security-policy|x-frame-options|strict-transport-security|set-cookie)$/.test(name)), body: whole };
}

/** What tells this page from others that are open at the same address. */
const own = crypto.getRandomValues(new Uint32Array(2)).reduce((name, number) => name + number.toString(36), "");
let served, helper = 0;
async function serves(tries = 5) {
  if (!("serviceWorker" in navigator)) throw new Error("this browser lets no page answer for a web server");
  // Its file can be lost on the way, too. Whoever asks meanwhile waits for the same try.
  const trying = served ??= stand();
  try { return await trying; } catch (error) {
    if (served === trying) { served = null; helper = Date.now(); notes.push(["the helper did not come", Math.round(performance.now())]); }
    if (!tries) throw error;
  }
  await new Promise((is) => setTimeout(is, 300));
  return serves(tries - 1);
}
/** Puts what answers for the machine's sites in its place. */
async function stand() {
  const script = new URL(`inside-worker.js${helper ? `?${helper}` : ""}`, import.meta.url).href;
  // Until 0.3.0 it stood over the whole page.
  for (const old of await navigator.serviceWorker.getRegistrations()) if (old.scope === `${base}/`) await old.unregister();
  const stands = await Promise.race([navigator.serviceWorker.register(script, { scope: `${base}/~/` }), new Promise((_, late) => setTimeout(late, 8000, new Error("what answers for the machine's web servers does not come")))]);
  for (const end = performance.now() + 10000; !(stands.active?.scriptURL === script && stands.active.state === "activated"); await new Promise((is) => setTimeout(is, 50)))
    if (performance.now() > end) throw new Error("the browser does not start what answers for the machine's web servers");
}
navigator.serviceWorker?.addEventListener("message", async ({ data, ports: [back] }) => {
  if (data?.ferry !== "ask" || data.of !== own) return;
  const answer = await ask(data).catch((error) => ({ status: 502, headers: [], body: encoder.encode(error.message) }));
  back.postMessage(answer, [answer.body.buffer]);
});

/** What a port inside the machine serves, as a site in this page. */
const sites = new Map();
async function site(port) {
  notes.push(["site", Math.round(performance.now())]);
  if (views.includes(sites.get(port))) return look(sites.get(port));
  const frame = node("iframe", { title: `What port ${port} of the machine serves` });
  const place = node("input", { value: "/", ariaLabel: "Path" });
  // A helper that has only just been put in place may lose the first thing it is asked, and then nothing arrives here.
  // Firefox may also give up the helper itself. Then another one takes its place.
  const go = (_, left = 12) => {
    const before = asks.length;
    notes.push(["goes", Math.round(performance.now())]);
    frame.src = `${base}/~/${port}-${own}${place.value.startsWith("/") ? "" : "/"}${place.value}`;
    clearTimeout(again);
    again = setTimeout(async () => {
      if (asks.length !== before || !left) return;
      if (left % 3 === 1) {
        helper = Date.now();
        served = null;
        notes.push(["another helper", Math.round(performance.now())]);
        await serves().catch(() => {});
      }
      go(null, left - 1);
    }, 1500);
  };
  let again = 0;
  const form = node("form", { onsubmit: (event) => { event.preventDefault(); go(); } }, place, node("button", { type: "submit", textContent: "Go" }));
  const one = view(`Port ${port}`, node("div", { className: "site" }, form, frame), { closes: () => waits.sites.delete(one) });
  sites.set(port, one);
  waits.sites.add(one);
  frame.addEventListener("load", () => {
    // Its first page is here once there is more in it than the words that it is asked again.
    try { if (frame.contentDocument?.URL.includes("/~/") && !frame.contentDocument.querySelector("meta[http-equiv=refresh]")) waits.sites.delete(one); } catch { waits.sites.delete(one); }
  });
  try { await serves(); notes.push(["served", Math.round(performance.now())]); go(); } catch (error) { waits.sites.delete(one); frame.replaceWith(message("serviceWorker" in navigator ? "The machine's site does not open" : "No sites in this browser", error.message, true, "serviceWorker" in navigator)); }
}

/** The ports something listens on inside the machine. */
async function listening() {
  const { text } = await output(["/bin/sh", "-c", "cat /proc/net/tcp /proc/net/tcp6 2>/dev/null"]);
  const ports = new Set();
  for (const line of text.split("\n")) {
    const [, local, , state] = line.trim().split(/\s+/);
    if (state === "0A") ports.add(parseInt(local.split(":").at(-1), 16));
  }
  return [...ports].filter((port) => ![22, 53, 5432, 3306, 6379].includes(port)).sort((a, b) => a - b);
}

// --- the machine -----------------------------------------------------------------------------------------------------

let whole = 0, consoleBox, map, about = null, settles;
const settled = new Promise((is) => { settles = is; });

/** How long ago, in words. */
function ago(then) {
  const seconds = Math.max(1, (Date.now() - then) / 1000);
  for (const [unit, size] of [["day", 86400], ["hour", 3600], ["minute", 60], ["second", 1]])
    if (seconds >= size) { const n = Math.floor(seconds / size); return `${n} ${unit}${n > 1 ? "s" : ""} ago`; }
}

function drawn(pieces, sizes) {
  const canvas = $("map"), count = Math.ceil(sizes[0] / 65536), columns = 512;
  canvas.width = columns;
  canvas.height = Math.max(8, Math.ceil(count / columns));
  const pen = canvas.getContext("2d");
  pen.fillStyle = "#11161b";
  pen.fillRect(0, 0, columns, canvas.height);
  map = (at, color) => { pen.fillStyle = color; pen.fillRect(at % columns, Math.floor(at / columns), 1, 1); };
  for (const at of pieces[0]) map(at, "#2c3640");
}

const heard = {
  bill: ({ head, parts }) => {
    const { machine, processor, taken } = head;
    document.title = `${machine.name} in this tab`;
    $("name").textContent = about?.title ?? `${machine.name} goes on in this tab`;
    $("line").textContent = `It was running under virtax on ${processor.model || "a server"} and was taken ${ago(taken)}: same memory, same disks, same programs. No server runs it now.`;
    window.ferry.packs = head.packs.map(({ digest }) => digest);
    whole = [...head.packs, ...(head.first ?? []).map((first) => first.pack)].reduce((size, pack) => size + pack.size, 0);
    $("whole").textContent = mib(whole);
    $("facts").hidden = false;
    for (const part of parts) if (part.kind === "memory") $("mapped").textContent = `Each dot is 64 KiB of its ${mib(part.size)} of memory. Bright ones were fetched because the machine touched them.`;
  },
  byte: () => { waits.byte = performance.now(); },
  more: ({ size, of }) => { waits.byte = performance.now(); waits.more = size < of ? { size, of, since: waits.more?.since ?? performance.now() } : null; },
  waits: (what) => { const now = performance.now();
    if (what.for) { waits.piece = now; if (now - (waits.ended ?? 0) > 1000) waits.byte = now; } else { waits.piece = 0; waits.ended = waits.byte = now; } },
  comes: ({ size, of }) => { waits.byte = performance.now(); waits.came = size; waits.of = of; $("fetched").textContent = mib(size); $("speed").textContent = `${Math.floor((size / of) * 100)} % of its start`; },
  runs: ({ pieces, sizes }) => {
    drawn(pieces, sizes);
    const box = node("div");
    const one = view("Console", box);
    consoleBox = new Terminal(box, { label: "The machine's console", typed: (bytes) => order("typed", { bytes }) });
    one.focus = () => consoleBox.focus();
    consoleBox.write(encoder.encode("\x1b[2mWhat the machine writes to its console from here on.\x1b[0m\r\n"));
    const more = node("button", { type: "button", className: "more", textContent: "+ shell", onclick: shell });
    $("tabs").append(more);
    shell();
    serves().catch(() => {});
  },
  // Everything a copy touched when it was tried is here now, and it was asked the same things in the same order.
  settled: async () => {
    notes.push(["settled", Math.round(performance.now())]);
    settles();
    for (const port of (await listening()).slice(0, 4))
      $("tabs").append(node("button", { type: "button", className: "more", textContent: `open port ${port}`, onclick: (event) => { event.target.remove(); site(port); } }));
  },
  console: ({ bytes }) => consoleBox?.write(bytes),
  wrote: ({ id, bytes, errors }) => runs.get(id)?.wrote(bytes, errors),
  ended: ({ id, how }) => { runs.get(id)?.ended(how); runs.delete(id); },
  tunnel: ({ id }) => tunnels.get(id)?.stands(),
  came: ({ id, bytes }) => tunnels.get(id)?.came(bytes),
  closed: ({ id }) => tunnels.get(id)?.closed(),
  goes: ({ speed, works, fetched, touched, wanted: some }) => {
    wanted.push(...some);
    $("fetched").textContent = mib(fetched);
    $("speed").textContent = works < 0.02 ? "asleep" : `${Math.round(speed)} million/s`;
    $("speed").title = "Instructions of the machine, run in software";
    for (let i = 0; i < touched.length; i += 2) if (touched[i] === 0) map?.(touched[i + 1], "#3ddc97");
  },
  note: ({ words }) => console.debug(words),
  went: ({ words: [at, ...words] }) => notes.push([...words, Math.round(at - performance.timeOrigin)]),
  off: () => { $("line").textContent = "The machine switched itself off. Load the page again to have it as it was taken."; $("speed").textContent = "off"; },
  failed: ({ why, where, title = "The machine cannot go on here" }) => {
    if (where) console.error(where);
    $("name").textContent = title; $("line").textContent = ""; $("facts").hidden = !whole; waits.start = false; waits.piece = 0; waits.sites.clear(); view("What happened", message(title, why, true, true)); },
};
if (!lacking.length) begin();
window.ferry = { output, order, listening, asks, notes, wanted };
delete sessionStorage.again;


/** Buttons that do what a visitor could try first. */
function tries(list) {
  $("tries").append(...list.map(({ label, port, type }) => node("button", {
    type: "button", textContent: label, disabled: true,
    onclick: () => { if (port) site(port); else { if (!views.includes(first)) { first = null; shell(); } first.types(type); } },
  })));
  settled.then(() => { for (const button of $("tries").children) button.disabled = false; });
}

/** A place can show one machine by itself: `about.json` beside the page names it, and says what the visitor sees. */
async function shown() {
  // Asked again every other second, by both names of the host in turn, until one answers; those before may still.
  return new Promise((done) => {
    let tries = 0;
    const other = base.replace(/^(https:\/\/[^/:]+\.(?:github\.io|test))(?=\/|$)/, "$1.");
    const ask = () => {
      const far = tries++ % 2 === 1 && other !== base;
      fetch(`${far ? other : base}/about.json`, far ? { credentials: "omit" } : {}).then(async (answer) => {
        if (answer.ok) { const said = await answer.json(); waits.byte = performance.now(); end(said); } else if (answer.status === 404 && !far) end(null);
      }).catch(() => {});
    };
    const again = setInterval(ask, 2000), end = (said) => { clearInterval(again); done(said); };
    ask();
  });
}

let [name, key] = location.hash.slice(1).split(".");
if (lacking.length) {
  waits.start = false;
  $("name").textContent = "This browser cannot run the machine";
  $("line").textContent = "";
  view("What is missing", message("It needs a newer browser", `A whole computer runs in this page, and this browser lacks what its processor is built with: ${lacking.join(", ")}. It works in Chrome or Edge 112, Firefox 121 and Safari 18.2 (also on an iPhone or iPad), and in anything newer.`, true));
} else {
  if (!name && (about = await shown())) {
    [name, key] = about.open.split(".");
    $("says").textContent = about.about;
    $("about").hidden = false;
    tries(about.tries ?? []);
  }
  if (name) order("open", { base, name, key: key ?? "", sparing: !!about, soon: about?.soon });
  else {
    waits.start = false;
    $("name").textContent = "No machine in this address";
    view("What is missing", message("No machine in this address", "Its link is not whole.", true));
    $("line").textContent = "A link that ferry made ends in # and the machine's name and key. This one has lost that part.";
  }
}
window.addEventListener("hashchange", () => location.reload());
