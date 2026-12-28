// Plays the visitor of the one-click try (run.sh), in a real browser, by the public link. It ends with 1 when anything is not as it
// has to be.
//
//   node judge.mjs BROWSER LINK SECONDS home|close [FOLDER]
import { drive, wait } from "../tab/test/driver.mjs";

const [browser, link, seconds, how, folder] = process.argv.slice(2), base = new URL(link).origin, wrong = [], said = { how };
const must = (what, good) => { console.log(good ? "ok   " : "WRONG", what); if (!good) wrong.push(what); };
const others = async (path, more) => { const answer = await fetch(base + path, { redirect: "manual", ...more }); return { status: answer.status, words: await answer.text() }; };
const numbers = async () => JSON.parse((await others("/numbers")).words), token = new URL(link).pathname;
const { run, until, later, picture, close, is } = await drive(browser)(link);
said.browser = is;
try {
  must("a preview of the link does not use it up", (await others(token)).status === 200 && (await others("/")).status === 404);
  await until("numbers on the first page", `return /confirmed/.test(document.getElementById("numbers").textContent)`, 20);
  console.log("     ", await run(`return document.getElementById("numbers").textContent`));
  if (folder) await picture(`${folder}/1-start.png`);
  const pressed = Date.now(), before = await numbers();
  await run(`document.getElementById("take").click()`);
  await until("server in the tab", `if (window.visit?.state === "over") throw new Error(visit.why + " " + visit.where); return window.visit?.state === "runs"`, +(process.env.COMES ?? 400));
  said.came = (Date.now() - pressed) / 1000;
  must("whoever comes second is turned away", (await others(token)).status === 410 && (await others(token, { method: "POST" })).status === 410 && (await others("/", { headers: { cookie: "visitor=guess" } })).status === 410);
  const asks = (command) => later(`let late = setTimeout(() => done({ how: "no answer" }), 30000); visit.output(${JSON.stringify(command)}).then((answer) => { clearTimeout(late); done(answer); })`);
  // The shell is open once it answers, and what it needs should have come with the machine.
  const typed = Date.now();
  await asks(["bash", "-lc", "ls; date"]);
  said.first = (Date.now() - typed) / 1000;
  const there = await numbers(), clients = await asks(["redis-cli", "info", "clients"]);
  said.inside = +/connected_clients:(\d+)/.exec(clients.text ?? "")?.[1];
  must("the Redis in the tab has the clients outside connected to it", said.inside >= there.clients);
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await wait(5000)) { const now = await numbers(); console.log("     ", JSON.stringify(now)); }
  // Between the two questions the clients write on, and each has one write under way that it has not been told of.
  const count = await asks(["sh", "-c", "redis-cli --raw mget $(redis-cli --raw keys 'try:client:*')"]), late = await numbers();
  const inside = (count.text ?? "").trim().split("\n").reduce((sum, n) => sum + +n, 0);
  must(`its own count, ${inside}, is what the clients were told, ${late.writes}`, inside > there.writes && Math.abs(late.writes - inside) < 200);
  said.inTab = late.writes - there.writes;
  said.page = await run(`return document.getElementById("clients-now").textContent + " " + [...document.querySelectorAll("#clients dl div")].map((one) => one.textContent).join(" | ")`);
  if (folder) await picture(`${folder}/2-runs.png`);
  if (how === "close") await close();
  else {
    await run(`document.getElementById("home").click()`);
    await until("server at home", `if (visit.state === "over") throw new Error(visit.why + " " + visit.where); return visit.state === "home"`, 60);
    said.held = await run("return visit.held");
    await wait(3000);
    said.end = await run(`return document.getElementById("clients-now").textContent`);
    must("the page says that nothing is lost", /The same \d+ clients are still connected, and no confirmed write is lost/.test(said.end));
    if (folder) await picture(`${folder}/3-home.png`);
  }
  await wait(12000);
  const after = await numbers();
  must("it goes on at home, with the same clients and all of their writes", after.connected === after.clients && after.lost === 0 && after.doubled === 0 && after.writes > late.writes + 50);
  must("and the link is used up", (await others(token)).status === 410);
  Object.assign(said, { longest: after.longest, waited: before.longest });
} catch (error) {
  must(error.message, false);
  if (folder) await picture(`${folder}/failed.png`).catch(() => {});
}
if (how !== "close") await close();
console.log(JSON.stringify(said));
process.exit(wrong.length ? 1 : 0);
