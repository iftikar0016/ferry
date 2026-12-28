// Takes a machine that is on a visit into a real browser, lets it stay, and ends the visit.
//
//   node visit.mjs BROWSER LINK SECONDS HOW [FOLDER]
//
// READS names a file in the machine that is read there first, and its SHA-256 is said.
// HOW is `home` (the page's button), `called` (somebody at the server calls it; this only waits), `close` (the browser is
// closed), or `reload`; `off` and `anew` have the machine switch itself off or restart, after it has written a row to its
// database, and `stands` has the browser stand still for three seconds before it sends the machine home. It says what the page measured, as JSON; pictures go into FOLDER.
import { execFileSync } from "node:child_process";
import { drive, wait } from "./driver.mjs";

const [browser, link, seconds, how, folder] = process.argv.slice(2), said = { how };
const { run, until, later, picture, close, is } = await drive(browser)(link);
said.browser = is;
let good = true;
try {
  const began = Date.now();
  await until("machine in the tab", `if (visit.state === "over") throw new Error(visit.why + " " + visit.where); return visit.state === "runs" || visit.state === "home"`, +(process.env.COMES ?? 300));
  said.came = (Date.now() - began) / 1000;
  const asks = (command) => later(`let late = setTimeout(() => done({ how: "no answer" }), 20000); visit.output(${JSON.stringify(command)}).then((answer) => { clearTimeout(late); done({ ...answer, now: Date.now() / 1000 }); })`);
  // The world's way in is virtax's; this is the tab's own, and what it says of the time there is asked as well.
  const clock = await asks(["date", "+%s.%N"]);
  said.shell = clock.how === 0;
  if (clock.how !== 0) { await run("visit.look()"); await wait(1000); said.looks = await run("return visit.notes.slice(-8)"); }
  said.clock = clock.how === 0 ? +(parseFloat(clock.text) - clock.now).toFixed(3) : clock;
  if (folder) await picture(`${folder}/runs.png`);
  // A file that the machine has not read before: all of it comes from the server's disk, over the line.
  if (process.env.READS) {
    const from = Date.now(), read = await later(`visit.output(["sha256sum", ${JSON.stringify(process.env.READS)}]).then(done)`);
    Object.assign(said, { read: read.text?.split(" ")[0], reading: (Date.now() - from) / 1000 });
    await until("the machine still in the tab", `if (visit.state === "over") throw new Error(visit.why + " " + visit.where); return visit.state === "runs"`, 5);
  }
  // Who in there keeps the processor busy.
  const busy = clock.how === 0 ? await asks(["sh", "-c", 'one() { for p in /proc/[0-9]*; do echo "$(cut -d" " -f14,15 $p/stat 2>/dev/null | tr " " "+" | sed "s/^$/0/") ${p#/proc/} $(cut -d" " -f2 $p/stat 2>/dev/null) $(tr "\\0" " " < $p/cmdline 2>/dev/null | cut -c1-50)"; done; }; one > /tmp/a; sleep 2; one > /tmp/b; awk \'{ split($1, n, "+"); t = n[1] + n[2]; if (NR == FNR) was[$2] = t; else if (t - was[$2] > 4) print t - was[$2], $2, $3, $4, $5, $6 }\' /tmp/a /tmp/b | sort -rn | head -8']) : null;
  said.busy = busy?.text?.trim().split("\n");
  const rows = [];
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await wait(Math.min(500, Math.max(0, end - Date.now())))) {
    const now = await run(`return visit.state === "runs" ? visit.goes : { state: visit.state, why: visit.why, where: visit.where }`);
    if (now?.state) { if (how !== "called") throw new Error(JSON.stringify(now)); break; }
    if (now) rows.push(now);
  }
  const middle = (of) => rows.map(of).sort((a, b) => a - b)[rows.length >> 1] ?? 0, most = (of) => Math.max(0, ...rows.map(of));
  Object.assign(said, { speed: Math.round(middle((r) => r.speed)), works: +middle((r) => r.works).toFixed(2), line: Math.round(middle((r) => r.line) / 1024), lineMost: Math.round(most((r) => r.line) / 1024), rounds: rows.at(-1)?.rounds, largest: most((r) => r.largest), pieces: rows.at(-1)?.told });
  if (how === "off" || how === "anew") {
    const wrote = await asks(["psql", "-h", "127.0.0.1", "-U", "postgres", "bench", "-c", "create table if not exists visited (at timestamptz); insert into visited values (now())"]);
    if (wrote.how !== 0) throw new Error(`the row is not written: ${JSON.stringify(wrote)}`);
    asks(["perl", "-e", `syscall(169, 0xfee1dead, 672274793, ${how === "off" ? "0x4321fedc" : "0x01234567"})`]).catch(() => {});
    await until("end of the machine", `return visit.state === "home" && visit.why`, 60);
    said.ended = await run("return visit.why");
  } else if (how === "close") { await close(); }
  else if (how === "reload") { await run("location.reload()"); }
  else {
    if (how === "stands") { execFileSync("pkill", ["-STOP", "chrome"]); await wait(3000); execFileSync("pkill", ["-CONT", "chrome"]); await wait(1000); }
    if (how === "home" || how === "stands") await run(`document.getElementById("home").click()`);
    await until("machine at home", `if (visit.state === "over") throw new Error(visit.why + " " + visit.where); return visit.state === "home"`, 60);
    said.held = await run("return visit.held");
    if (folder) await picture(`${folder}/home.png`);
  }
  said.notes = (await run("return visit.notes.slice(-8)").catch(() => [])) ?? [];
} catch (error) {
  good = false;
  said.failed = error.message;
  said.notes = await run("return visit.notes.slice(-30)").catch(() => []);
  if (folder) await picture(`${folder}/failed.png`).catch(() => {});
}
await close();
console.log(JSON.stringify(said));
process.exit(good ? 0 : 1);
