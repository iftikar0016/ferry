# Runs inside docker.io/library/node as its command: a small web server in Node that counts in memory and in a file.
mkdir -p /srv/app && cd /srv/app && cat > server.js <<'JS'
const http = require("http"), crypto = require("crypto"), fs = require("fs");
let count = 0, asked = 0;
const born = new Date().toISOString(), secret = crypto.randomBytes(8).toString("hex");
setInterval(() => fs.writeFileSync("count", String(++count)), 500);
http.createServer((question, answer) => {
  const url = new URL(question.url, "http://here"), text = (words) => { answer.setHeader("content-type", "text/plain; charset=utf-8"); answer.end(words + "\n"); };
  asked++;
  if (url.pathname === "/hash") return text(crypto.createHash("sha256").update(url.searchParams.get("of") ?? "").digest("hex"));
  if (url.pathname === "/primes") { const n = +url.searchParams.get("below"), s = new Uint8Array(n).fill(1); let c = 0; for (let i = 2; i < n; i++) if (s[i]) { c++; for (let j = i * i; j < n; j += i) s[j] = 0; } return text(c); }
  if (url.pathname === "/state") { answer.setHeader("content-type", "application/json"); return answer.end(JSON.stringify({ born, secret, count, asked, node: process.version })); }
  answer.setHeader("content-type", "text/html; charset=utf-8");
  answer.end(`<!doctype html><meta charset="utf-8"><title>Node inside</title><link rel="stylesheet" href="/style.css"><h1>Node ${process.version}</h1><p>Started ${born}, and has counted to <b id="n">${count}</b> since.</p><p>Its secret, made then and only in its memory: <code>${secret}</code></p><script>setInterval(async () => { n.textContent = (await (await fetch("/state")).json()).count }, 1000)</script>`);
}).listen(8080, () => console.log("listening on 8080"));
JS
exec node server.js
