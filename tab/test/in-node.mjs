// The page's own worker without a page, for tests: worker.js runs as it is in a thread of Node, and what it would ask a
// web server for comes from folders of this computer.
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

if (!isMainThread) {
  const file = (url) => fileURLToPath(String(url));
  // A line like a slow one: DELAY milliseconds until an answer begins, and RATE bytes a millisecond from then on.
  const delay = +(process.env.DELAY ?? 0), rate = +(process.env.RATE ?? Infinity);
  globalThis.postMessage = (message, moved) => parentPort.postMessage(message, moved);
  globalThis.onmessage = null;
  globalThis.fetch = async (url, { headers } = {}) => {
    if (!fs.existsSync(file(url))) return { ok: false, status: 404 };
    const range = /bytes=(\d+)-(\d+)/.exec(headers?.range ?? "");
    const bytes = range ? stretch(file(url), +range[1], +range[2] + 1) : new Uint8Array(fs.readFileSync(file(url)));
    if (delay) await new Promise((done) => setTimeout(done, delay + bytes.length / rate));
    return new Response(bytes, { status: range ? 206 : 200, headers: { "content-type": /wasm$/.test(url) ? "application/wasm" : "application/octet-stream" } });
  };
  const stretch = (at, from, until) => {
    const fd = fs.openSync(at), bytes = new Uint8Array(Math.min(until, fs.fstatSync(fd).size) - from);
    fs.readSync(fd, bytes, 0, bytes.length, from);
    fs.closeSync(fd);
    return bytes;
  };
  globalThis.XMLHttpRequest = class {
    open(_, url) { this.url = url; }
    setRequestHeader(_, value) { [, this.from, this.until] = /bytes=(\d+)-(\d+)/.exec(value).map(Number); }
    send() {
      this.status = 206;
      this.response = stretch(file(this.url), this.from, this.until + 1).buffer;
      if (delay) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, delay + this.response.byteLength / rate);
    }
  };
  // PACE: how much faster time goes, inside and out, to see in a minute what a machine does in an hour.
  const pace = +(process.env.PACE ?? 1);
  if (pace !== 1) {
    const now = performance.now.bind(performance), later = globalThis.setTimeout;
    performance.now = () => now() * pace;
    globalThis.setTimeout = (does, milliseconds, ...more) => later(does, milliseconds / pace, ...more);
  }
  parentPort.on("message", (data) => globalThis.onmessage({ data }));
  await import(pathToFileURL(path.join(workerData.page, "worker.js")));
}

/** Opens the machine `name.KEY` of a folder with the page built in `page`, and gives ways to talk to it. */
export async function open(page, folder, link, { heard = () => {} } = {}) {
  const thread = new Worker(fileURLToPath(import.meta.url), {
    workerData: { page: path.resolve(page) },
    // As little as a browser gives a worker. Node would give it eight times that, and hide what fails there.
    resourceLimits: { stackSizeMb: 0.5 },
  });
  const runs = new Map(), last = {};
  let next = 1;
  const [name, key] = link.split("#").at(-1).split(".");
  await new Promise((runs_, failed) => {
    thread.on("error", failed);
    thread.on("message", (message) => {
      heard(message);
      last[message.what] = message;
      if (message.what === "runs") runs_();
      if (message.what === "failed") { failed(new Error(message.why)); for (const one of runs.values()) one.ended(`the machine failed: ${message.why}`); }
      if (message.what === "wrote") runs.get(message.id)?.wrote(message);
      if (message.what === "ended") runs.get(message.id)?.ended(message.how);
    });
    thread.postMessage({ does: "open", base: pathToFileURL(path.resolve(folder)).href, name, key });
  });
  const output = (command, { most = 120 } = {}) => new Promise((done) => {
    const id = next++, pieces = [], wrong = [];
    const end = (how) => { clearTimeout(late); runs.delete(id); done({ how, text: Buffer.concat(pieces).toString(), errors: Buffer.concat(wrong).toString() }); };
    const late = setTimeout(() => { thread.postMessage({ does: "stop", id }); end(`no answer in ${most} s`); }, most * 1000);
    runs.set(id, { wrote: ({ bytes, errors }) => (errors ? wrong : pieces).push(Buffer.from(bytes)), ended: end });
    thread.postMessage({ does: "run", id, command });
  });
  return { thread, last, output, close: () => thread.terminate() };
}
