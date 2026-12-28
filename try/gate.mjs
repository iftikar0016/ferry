// The gate before a visit's page: it lets one browser through, the first that presses the button, and nobody after it.
//
//   TOKEN=... CLIENTS=FILE STATE=FILE ENDS=FILE node gate.mjs PORT FERRY
//
// The link stands in the log of a public run, where others can read it. So it is good for one visitor: whoever presses the
// button first gets a cookie, and everything of the visit is given out for that cookie alone. Looking at the page does not use
// the link up, for programs that show a preview of a link look at it too. The key of the visit is behind the `#` of the link,
// which no browser sends to anybody: it does not come by here.
//
// PORT is where this listens, on this computer alone, and FERRY the port of `ferry visit`. CLIENTS is what the clients outside
// note of themselves (clients.mjs), which the page shows. STATE is written for run.sh: whether somebody has come.
import http from "node:http";
import net from "node:net";
import fs from "node:fs";
import crypto from "node:crypto";

const [port, ferry] = process.argv.slice(2).map(Number), { TOKEN: token, CLIENTS: clients, STATE: state, ENDS: ends } = process.env;
const here = new URL(".", import.meta.url);
/** What of ours is given out: to everybody, for the page with the button needs it. */
const ours = { "/try.css": "text/css", "/start.js": "text/javascript", "/clients.js": "text/javascript" };
const always = {
  "cache-control": "no-store", "referrer-policy": "no-referrer", "x-content-type-options": "nosniff", "x-frame-options": "DENY", "x-robots-tag": "noindex, nofollow",
  "cross-origin-opener-policy": "same-origin", "cross-origin-embedder-policy": "require-corp", "cross-origin-resource-policy": "same-origin",
};
let visitor = null;
const came = { came: null, line: false };
const notes = () => fs.writeFileSync(state, JSON.stringify(came));
notes();

const same = (one, other) => { const [a, b] = [one, other].map((words) => crypto.createHash("sha256").update(words).digest()); return crypto.timingSafeEqual(a, b); };
/** Whether this is the one browser that has the visit. */
const is = (request) => {
  const has = /(?:^|;\s*)visitor=([\w-]+)/.exec(request.headers.cookie ?? "")?.[1];
  return visitor !== null && has !== undefined && same(has, visitor);
};
const says = (response, status, kind, holds, more = {}) => { response.writeHead(status, { ...always, "content-type": kind, "content-length": Buffer.byteLength(holds), ...more }); response.end(holds); };
const page = (name) => fs.readFileSync(new URL(name, here));
const strict = { "content-security-policy": "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src data:; base-uri 'none'; form-action 'none'" };
const html = "text/html; charset=utf-8";
const closed = (response, status, words) => says(response, status, html, page("closed.html").toString().replace("WORDS", words), strict);
const USED = "This link worked once, and somebody has used it. For a server of your own, start the workflow again.";

function numbers() {
  let holds = {};
  try { holds = JSON.parse(fs.readFileSync(clients)); } catch { /* They have not begun yet. */ }
  return JSON.stringify({ ...holds, left: Math.max(0, Math.round(Number(fs.readFileSync(ends, "utf8")) - Date.now() / 1000)), taken: visitor !== null });
}

/** Hands on what Ferry's page and its worker ask for, and puts our part into the page. */
function passes(request, response, path) {
  const asks = http.request({ host: "127.0.0.1", port: ferry, path, method: "GET", agent: false }, (answer) => {
    const parts = [];
    answer.on("data", (part) => parts.push(part));
    answer.on("error", () => response.destroy());
    answer.on("end", () => {
      let holds = Buffer.concat(parts);
      if (path === "/" && answer.statusCode === 200) holds = Buffer.from(holds.toString().replace("</header>", `${page("clients.html")}</header>`).replace("</html>", '<link rel="stylesheet" href="try.css"><script type="module" src="clients.js"></script>\n</html>'));
      says(response, answer.statusCode, answer.headers["content-type"] ?? "text/plain", holds);
    });
  });
  // The visit is over, and Ferry's page has gone with it.
  asks.on("error", () => (response.headersSent ? response.destroy() : closed(response, 410, "The visit is over, and the server is home again. To see it once more, start the workflow again.")));
  asks.end();
}

const server = http.createServer((request, response) => {
  const path = (request.url ?? "/").split("?")[0], reads = request.method === "GET";
  if (reads && path === "/numbers") return says(response, 200, "application/json", numbers());
  if (reads && Object.hasOwn(ours, path)) return says(response, 200, ours[path], page(path.slice(1)));
  const right = path.length > 1 && same(path.slice(1), token);
  if (right && is(request)) return says(response, 200, html, page("start.html"), strict);
  if (right && visitor !== null) return closed(response, 410, USED);
  if (right && reads) return says(response, 200, html, page("start.html"), strict);
  if (right && request.method === "POST") {
    // From here on nobody else gets in. Nothing is waited for between the look and this line, so there cannot be two.
    visitor = crypto.randomBytes(32).toString("base64url");
    came.came = Date.now();
    notes();
    return says(response, 200, "text/plain", "yours", { "set-cookie": `visitor=${visitor}; Path=/; HttpOnly; Secure; SameSite=Strict` });
  }
  if (!is(request)) return closed(response, visitor === null ? 404 : 410, visitor === null ? "Nothing is here. The link is longer than this: copy all of it." : USED);
  if (!reads) return closed(response, 405, "That cannot be done here.");
  passes(request, response, path);
});

/** The line of the visit, a WebSocket: from its first bytes on it is only handed through. */
server.on("upgrade", (request, socket, first) => {
  socket.on("error", () => socket.destroy());
  // A page of another site cannot open it either: its browser says where it comes from.
  let from = null;
  try { from = new URL(request.headers.origin).host; } catch { /* It does not say. */ }
  if (request.url !== "/line" || !is(request) || from !== request.headers.host) return socket.end("HTTP/1.1 403 Forbidden\r\nconnection: close\r\ncontent-length: 0\r\n\r\n");
  const line = net.connect(ferry, "127.0.0.1", () => {
    line.write(`GET /line HTTP/1.1\r\nhost: 127.0.0.1:${ferry}\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-version: 13\r\nsec-websocket-key: ${String(request.headers["sec-websocket-key"]).replace(/[^\w+/=]/g, "")}\r\n\r\n`);
    if (first.length) line.write(first);
    socket.pipe(line);
    line.pipe(socket);
    came.line = true;
    notes();
  });
  for (const one of [line, socket]) { one.setNoDelay(true); one.setTimeout(0); }
  line.on("error", () => socket.destroy());
  // Whichever end goes, the other goes with it: that is how the server hears that the tab is closed.
  line.on("close", () => { socket.destroy(); came.line = false; notes(); });
  socket.on("close", () => line.destroy());
});
server.requestTimeout = 20_000;
server.listen(port, "127.0.0.1", () => console.log(`the gate is at ${port}`));
