# Runs inside docker.io/library/node:24-alpine as its command: a made-up shop with nothing real in it. Its customers buy
# something every other second. What it sold lies in a database on its disk; its till and its name badge are in memory.
mkdir -p /shop && cd /shop && cat > shop.js <<'JS'
const http = require("node:http"), { DatabaseSync } = require("node:sqlite"), { randomInt } = require("node:crypto");
const db = new DatabaseSync("orders.db");
db.exec("pragma journal_mode = wal; create table if not exists orders (id integer primary key, at integer, who text, what text, price integer)");
const buy = db.prepare("insert into orders (at, who, what, price) values (?, ?, ?, ?)");
const goods = [["brass lantern", 48], ["wool blanket", 65], ["tide table 2027", 9], ["signal whistle", 14], ["enamel mug", 12], ["storm matches", 6], ["rope, 20 m", 31], ["sea chart", 27], ["thermos", 38], ["oilskin hat", 44]];
const people = ["Ada", "Bram", "Chidi", "Dana", "Elif", "Finn", "Goro", "Hana", "Ivo", "Jun", "Kaya", "Lars", "Mina", "Noor", "Otto", "Priya"];
const pick = (list) => list[randomInt(list.length)];
const born = Date.now(), badge = `${pick(["amber", "salt", "north", "low", "slow", "clear"])}-${pick(["gull", "buoy", "tide", "keel", "fog", "harbour"])}-${randomInt(100, 1000)}`;
let till = 0, sold = 0;
const sell = (who, what) => { const [name, price] = goods.find(([one]) => one === what) ?? pick(goods); buy.run(Date.now(), who, name, price); till += price; sold++; };
setInterval(() => sell(pick(people), null), 2000);
const text = (value) => String(value).replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
const state = () => ({ badge, born, till, sold, orders: db.prepare("select id, at, who, what, price from orders order by id desc limit 9").all(), inDatabase: db.prepare("select count(*) n, sum(price) total from orders").get() });
http.createServer((ask, answer) => {
  const url = new URL(ask.url, "http://shop");
  if (url.pathname === "/state") { answer.setHeader("content-type", "application/json"); return answer.end(JSON.stringify(state())); }
  if (url.pathname === "/buy") { sell(url.searchParams.get("who")?.slice(0, 20) || "You", url.searchParams.get("what")); answer.setHeader("content-type", "application/json"); return answer.end(JSON.stringify(state())); }
  if (url.pathname !== "/") { answer.statusCode = 404; return answer.end("There is nothing here.\n"); }
  answer.setHeader("content-type", "text/html; charset=utf-8");
  answer.end(`<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Harbour Supplies</title><style>
:root{color-scheme:light}body{margin:0;font:16px/1.5 Georgia,serif;background:#f3efe6;color:#20303a}main{max-width:900px;margin:0 auto;padding:26px 22px}h1{margin:0;font-size:30px;letter-spacing:-.01em}p{margin:2px 0 18px;color:#5c6b73}
.now{display:grid;grid-template-columns:repeat(3,1fr);gap:12px;margin:18px 0}.now div{background:#fff;border:1px solid #dcd5c5;border-radius:10px;padding:12px 16px}.now b{display:block;font-size:25px;font-variant-numeric:tabular-nums}.now span{color:#5c6b73;font-size:14px}
table{width:100%;border-collapse:collapse;background:#fff;border:1px solid #dcd5c5;border-radius:10px;overflow:hidden}td{padding:6px 14px;border-top:1px solid #eee8da}tr:first-child td{border-top:0}td:first-child,td:last-child{color:#5c6b73;font-variant-numeric:tabular-nums}td:last-child{text-align:right}tr.you td{background:#fff3d1;font-weight:700}
.goods{display:flex;flex-wrap:wrap;gap:8px;margin:18px 0}button{font:15px Georgia,serif;background:#20303a;color:#fff;border:0;border-radius:8px;padding:7px 13px;cursor:pointer}</style>
<main><h1>Harbour Supplies</h1><p>A made-up shop. One Node process and one SQLite file.</p>
<div class="now"><div><b id="till"></b><span>in the till, in memory</span></div><div><b id="n"></b><span>orders in the database</span></div><div><b id="badge"></b><span>this server's badge, drawn as it started</span></div></div>
<div class="goods">${goods.slice(0, 6).map(([name, price]) => `<button data-what="${text(name)}">Buy a ${text(name)}, ${price}</button>`).join("")}</div>
<table id="orders"></table></main><script>
const show = (s) => { till.textContent = s.till.toLocaleString("en"); n.textContent = s.inDatabase.n.toLocaleString("en"); badge.textContent = s.badge; orders.replaceChildren(...s.orders.map((o) => { const row = document.createElement("tr"); row.className = o.who === "You" ? "you" : ""; for (const v of ["#" + o.id, o.who, o.what, o.price]) row.insertCell().textContent = v; return row; })); };
const ask = (path) => fetch(path).then((r) => r.json()).then(show); ask("state"); setInterval(() => ask("state"), 1000);
document.querySelector(".goods").onclick = (e) => { const what = e.target.dataset.what; if (what) ask("buy?who=You&what=" + encodeURIComponent(what)); };</script></html>`);
}).listen(8080, () => console.log("Harbour Supplies is open on port 8080"));
JS
exec node --disable-warning=ExperimentalWarning shop.js
