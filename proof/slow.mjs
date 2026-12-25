// Serves a folder over a line of so many Mbit/s. While the file CUT exists the line is dead: what runs stands still, and
// nothing new is answered.
//
//   node slow.mjs FOLDER PORT MBIT CUT
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const [folder, port, mbit, cut] = process.argv.slice(2);
const wait = (ms) => new Promise((done) => setTimeout(done, ms)), dead = () => fs.existsSync(cut);
let free = Date.now();
const turn = async (bytes) => { const now = Date.now(); free = Math.max(free, now) + (bytes * 8) / (mbit * 1000); await wait(free - now); while (dead()) await wait(50); };
http.createServer(async (question, answer) => {
  const file = path.join(folder, path.normalize(decodeURIComponent(question.url.split("?")[0])));
  answer.on("error", () => {});
  while (dead()) { if (answer.destroyed) return; await wait(50); }
  if (!fs.existsSync(file) || !fs.statSync(file).isFile()) { answer.writeHead(404); answer.end(); return; }
  const size = fs.statSync(file).size, part = /^bytes=(\d+)-(\d*)$/.exec(question.headers.range ?? "");
  const from = part ? +part[1] : 0, until = part?.[2] ? Math.min(+part[2], size - 1) : size - 1;
  answer.writeHead(part ? 206 : 200, { "content-length": until - from + 1, ...(part ? { "content-range": `bytes ${from}-${until}/${size}` } : {}) });
  const bytes = fs.readFileSync(file).subarray(from, until + 1);
  for (let at = 0; at < bytes.length && !answer.destroyed; at += 65536) { const some = bytes.subarray(at, at + 65536); await turn(some.length); answer.write(some); }
  answer.end();
}).listen(+port);
