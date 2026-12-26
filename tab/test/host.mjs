// Serves a folder as a plain host for files does, GitHub Pages for one: parts of files when asked, and none of the
// headers `ferry serve` sends.
//
//   node host.mjs FOLDER PORT [PAGE]       PAGE: a folder whose files are taken before those in FOLDER
import fs from "node:fs";
import http from "node:http";
import http2 from "node:http2";
import path from "node:path";

const [folder, port, page] = process.argv.slice(2);
// LOSES=0.1: one answer in ten begins and then stands still for good, as on a bad line; the page's own scripts excepted.
const loses = +(process.env.LOSES ?? 0);
const kinds = { ".html": "text/html; charset=utf-8", ".js": "application/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".json": "application/json; charset=utf-8" };
// STUCK=0.2: one file in five never comes under its own name, as when a cache is stuck on it, and does when it is spelt
// another way. HELPER=broken: what answers for the web servers inside fails, until the page puts another in its place.
// SLOW=400: every answer comes so many milliseconds later, as from far away.
const stuck = +(process.env.STUCK ?? 0), sticks = new Map(), slow = +(process.env.SLOW ?? 0);
// RACE=1200: the first pieces of each visit come so many milliseconds late, while the page sets everything else up.
let opened = 0;
// TLS=folder with key.pem and cert.pem: speaks HTTP/2 as GitHub Pages does, where all requests share one connection, and says
// over which connection each request came.
const secure = process.env.TLS, began = Date.now();
let sessions = 0;
const serves = async (question, answer) => {
  if (secure) {
    const over = question.stream?.session ?? question.socket;
    over.number ??= ++sessions;
    console.log(`${Date.now() - began} connection ${over.number} ${question.authority ?? question.headers.host} ${question.url.slice(0, 40)} ${question.headers.range ?? ""}`);
    answer.stream?.on("error", () => {});
  }
  // DROPS=0.2: one answer in five breaks off in the middle, whatever was asked; the page itself excepted.
  if (question.url !== "/" && Math.random() < +(process.env.DROPS ?? 0)) { answer.writeHead(200, { "content-type": kinds[path.extname(question.url.split("?")[0])] ?? "application/octet-stream", "content-length": 5000 }); answer.write("/"); setTimeout(() => question.socket.destroy(), 20); return; }
  if (slow) await new Promise((done) => setTimeout(done, slow));
  if (question.url === "/") opened = Date.now();
  if (question.headers.range && Date.now() - opened < 2500) await new Promise((done) => setTimeout(done, +(process.env.RACE ?? 0)));
  if (process.env.HELPER && question.url.endsWith("/inside-worker.js")) {
    answer.writeHead(200, { "content-type": kinds[".js"] });
    answer.end('self.addEventListener("install", () => self.skipWaiting()); self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim())); self.addEventListener("fetch", (e) => { if (e.request.url.includes("/~/")) e.respondWith(Response.error()); });');
    return;
  }
  if (!/%|\.\w{2,4}$|\/$/.test(question.url.replace(/\.(z|bill)$/, "")) && sticks.set(question.url, sticks.get(question.url) ?? Math.random() < stuck).get(question.url)) return;
  let name = path.normalize(decodeURIComponent(question.url.split(/[?#]/)[0]));
  if (name.endsWith("/")) name += "index.html";
  const file = [page, folder].filter(Boolean).map((from) => path.join(from, name)).find((one) => fs.existsSync(one) && fs.statSync(one).isFile());
  if (!file) { answer.writeHead(404, { "content-type": "text/html" }); answer.end("<h1>404</h1>"); return; }
  const size = fs.statSync(file).size, head = { "content-type": kinds[path.extname(file)] ?? "application/octet-stream", "accept-ranges": "bytes", "cache-control": "max-age=600", "access-control-allow-origin": "*" };
  const part = /^bytes=(\d+)-(\d*)$/.exec(question.headers.range ?? "");
  const from = part ? +part[1] : 0, until = part?.[2] ? Math.min(+part[2], size - 1) : size - 1;
  answer.writeHead(part ? 206 : 200, { ...head, "content-length": until - from + 1, ...(part ? { "content-range": `bytes ${from}-${until}/${size}` } : {}) });
  if (!kinds[path.extname(file)] && Math.random() < loses) { answer.write(fs.readFileSync(file).subarray(from, from + Math.min(1000, until - from))); return; }
  fs.createReadStream(file, { start: from, end: until }).pipe(answer);
};
const server = secure ? http2.createSecureServer({ allowHTTP1: true, key: fs.readFileSync(`${secure}/key.pem`), cert: fs.readFileSync(`${secure}/cert.pem`) }, serves) : http.createServer(serves);
server.on("sessionError", () => {});
server.listen(+port, () => console.log(`listens on ${port}`));
