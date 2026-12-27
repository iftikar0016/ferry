// Takes a machine that is on a visit into a real browser, lets it stay, and ends the visit.
//
//   node visit.mjs BROWSER LINK SECONDS HOW [FOLDER]
//
// HOW is `home` (the page's button), `called` (somebody at the server calls it; this only waits), `close` (the browser is
// closed), or `reload`. It says what the page measured, as JSON; pictures go into FOLDER.
import { drive, wait } from "./driver.mjs";

const [browser, link, seconds, how, folder] = process.argv.slice(2), said = { how };
const { run, until, later, picture, close, is } = await drive(browser)(link);
said.browser = is;
let good = true;
try {
  const began = Date.now();
  await until("machine in the tab", `if (visit.state === "over") throw new Error(visit.why + " " + visit.where); return visit.state === "runs" || visit.state === "home"`, 300);
  said.came = (Date.now() - began) / 1000;
  const asks = (command) => later(`let late = setTimeout(() => done({ how: "no answer" }), 20000); visit.output(${JSON.stringify(command)}).then((answer) => { clearTimeout(late); done({ ...answer, now: Date.now() / 1000 }); })`);
  // The world's way in is virtax's; this is the tab's own, and what it says of the time there is asked as well.
  const clock = await asks(["date", "+%s.%N"]);
  said.shell = clock.how === 0;
  if (clock.how !== 0) { await run("visit.look()"); await wait(1000); said.looks = await run("return visit.notes.slice(-8)"); }
  said.clock = clock.how === 0 ? +(parseFloat(clock.text) - clock.now).toFixed(3) : clock;
  if (folder) await picture(`${folder}/runs.png`);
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
  if (how === "close") { await close(); }
  else if (how === "reload") { await run("location.reload()"); }
  else {
    if (how === "home") await run(`document.getElementById("home").click()`);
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
