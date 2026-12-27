// The page of a visit: it shows what the worker says of the machine, and has a shell in it.
import { Terminal } from "./terminal.js";

const at = (id) => document.getElementById(id), encoder = new TextEncoder();
const size = (bytes) => (bytes < 1 << 20 ? `${Math.round(bytes / 1024)} KiB` : `${(bytes / (1 << 20)).toFixed(bytes < 10 << 20 ? 1 : 0)} MiB`);
const worker = new Worker(new URL("visit-worker.js", import.meta.url), { type: "module" });
const order = (does, more = {}) => worker.postMessage({ does, ...more });
const waits = (words) => { at("waits").hidden = !words; at("waiting").textContent = words ?? ""; };
const runs = new Map();
let next = 1, name = "The machine", came = 0, whole = 0, sent = 0;
/** What tests and curious visitors read: where the visit is at, what was measured, and what the machine's board noted. */
const visit = { state: "asks", goes: null, words: {}, notes: [] };
window.visit = visit;

function shell() {
  const id = next++, box = document.createElement("div");
  box.className = "view";
  at("views").append(box);
  let now = { columns: 80, rows: 24 };
  const terminal = new Terminal(box, {
    label: "Shell in the machine",
    typed: (bytes) => order("type", { id, bytes }),
    resized: (to) => { now = to; order("resize", { id, terminal: to }); },
  });
  runs.set(id, { wrote: (bytes) => terminal.write(bytes), ended: () => terminal.write(encoder.encode("\r\n\x1b[2mThe shell has ended.\x1b[0m\r\n")) });
  order("run", { id, terminal: now, env: { TERM: "xterm-256color" }, command: ["/bin/sh", "-c", "cd ~ 2>/dev/null; if command -v bash >/dev/null; then exec bash -il; else exec sh -il; fi"] });
  terminal.focus();
}
/** The whole of what a command writes. */
visit.output = (command) => new Promise((done) => {
  const id = next++, said = [[], []], words = (parts) => { const all = new TextDecoder(); return parts.map((part) => all.decode(part, { stream: true })).join("") + all.decode(); };
  runs.set(id, { wrote: (bytes, errors) => said[+errors].push(bytes), ended: (how) => done({ how, text: words(said[0]), errors: words(said[1]) }) });
  order("run", { id, command });
});

const says = {
  comes: (now) => { ({ name, memory: whole } = now); at("name").textContent = `${name} is coming`; document.title = `${name} is coming`; visit.state = "comes"; },
  memory: ({ bytes }) => { came += bytes; waits(`${size(came)} of its ${size(whole)} of memory came, while it runs on its server`); },
  runs: () => {
    visit.state = "runs";
    waits();
    at("name").textContent = document.title = `${name} runs in this tab`;
    at("line").textContent = "Its processor, its memory and its network card are in this page now.";
    at("facts").hidden = at("about").hidden = false;
    at("says").textContent = "Its server passes on what the world sends it, and lets its answers out once it has everything the machine changed before them.";
    shell();
  },
  goes: (now) => {
    visit.goes = now;
    at("speed").textContent = now.works < 0.02 ? "asleep" : `${Math.round(now.speed)} million/s`;
    sent += now.line / 2;
    at("told").textContent = `${size(now.line)}/s`;
  },
  words: (now) => { Object.assign(visit.words, now); if ("open" in now) at("open").textContent = now.open; if (now.held) at("held").textContent = `${now.held.toFixed(2)} s`; },
  leaves: () => { visit.state = "leaves"; at("home").disabled = true; at("name").textContent = `${name} goes home`; },
  off: () => { visit.state = "leaves"; at("name").textContent = `${name} has switched itself off`; },
  over: ({ why, home, held, where }) => {
    Object.assign(visit, { state: home ? "home" : "over", why, where, held });
    at("home").disabled = true;
    document.title = at("name").textContent = home ? `${name} is home` : "The visit is over";
    at("line").textContent = home ? "It runs on its server again. This tab has nothing of it any more that counts." : `${why}. If it was here, it goes on at its server.`;
    at("says").textContent = home && held ? `It was held still for ${held.toFixed(2)} s on its way home.` : "";
    waits();
    if (!home && !runs.size) waits(why);
  },
  wrote: ({ id, bytes, errors }) => runs.get(id)?.wrote(bytes, errors),
  ended: ({ id, how }) => { runs.get(id)?.ended(how); },
  note: ({ words }) => { visit.notes.push(words); },
};
worker.onmessage = ({ data }) => says[data.what]?.(data);
worker.onerror = (event) => says.over({ why: event.message || "the page's program does not load", home: false });
at("home").onclick = () => { at("home").disabled = true; order("home"); };
visit.home = () => order("home");
visit.look = () => order("look");
const key = location.hash.slice(1);
if (key) order("open", { key });
else says.over({ why: "There is no key at the end of this address: was all of the link copied?", home: false });
