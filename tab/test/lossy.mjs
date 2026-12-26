// Visits the demo over a bad line, and says what a visitor sees meanwhile: `line.sh` makes the line.
//
//   node lossy.mjs chrome|firefox ADDRESS TIMES SECONDS
import fs from "node:fs";
import { PROMPT, drive, wait } from "./driver.mjs";

const [browser, address, times, patience] = process.argv.slice(2), open = drive(browser), said = "/tmp/host.log";
/** A black box with nothing to read in it, where the machine should be. */
const EMPTY = `(() => { const box = document.getElementById("views"); if (!box) return false; const r = box.getBoundingClientRect(); return r.height > 60 && !box.innerText.trim() && !box.querySelector("iframe") && !(document.getElementById("waits")?.offsetHeight); })()`;
let good = 0;
for (let number = 1; number <= +times; number++) {
  const from = fs.existsSync(said) ? fs.statSync(said).size : 0;
  let visit;
  try { visit = await open(address, { patience: +patience }); } catch (error) { console.log(`${number}. the page itself did not come: ${error.message.slice(0, 120)}`); continue; }
  const { run, close } = visit, took = {}, words = new Set();
  const began = Date.now() - (await run("return performance.now()").catch(() => 0));
  let empty = 0, since = 0, pressed = false, presses = 0;
  for (const end = Date.now() + patience * 1000; Date.now() < end; await wait(200)) {
    const now = await run(`const inside = document.querySelector(".view:not([hidden]) iframe")?.contentDocument;
      return { at: performance.now(), shell: !!(() => { ${PROMPT} })(), shop: /-/.test(inside?.getElementById("badge")?.textContent ?? ""), empty: ${EMPTY}, words: document.getElementById("waits")?.offsetHeight ? document.getElementById("waits").innerText : "", again: [...document.querySelectorAll("button.again")].some((b) => b.offsetHeight && !b.disabled), name: document.getElementById("name")?.textContent }`).catch(() => null);
    if (!now) continue;
    if (now.empty) { since ||= now.at; empty = Math.max(empty, now.at - since); } else since = 0;
    if (now.words) words.add(now.words.replace(/\d+/g, "N").replace(/\s+/g, " "));
    // A visitor presses the button when it is offered, and goes on with what has come.
    if (now.again) { presses++; pressed = false; await run(`[...document.querySelectorAll("button.again")].find((b) => b.offsetHeight && !b.disabled).click()`).catch(() => {}); await wait(1500); continue; }
    if (now.shell) took.shell ??= ((Date.now() - began) / 1000).toFixed(1);
    if (now.shell && !pressed) pressed = await run(`const b = [...document.querySelectorAll("#tries button")].find((b) => b.textContent.startsWith("Buy") && !b.disabled); b?.click(); return !!b`).catch(() => false);
    if (now.shop) { took.shop = ((Date.now() - began) / 1000).toFixed(1); break; }
  }
  if (took.shop) good++;
  const notes = await run(`return ferry.notes.map((n) => n.join(" "))`).catch(() => []);
  console.log(`${number}. ${took.shop ? "well" : "FAILED"}: shell ${took.shell ?? "never"}, shop ${took.shop ?? "never"}${presses ? `, pressed Try again ${presses} times` : ""}, empty box at most ${(empty / 1000).toFixed(1)} s; it said: ${[...words].join(" | ") || "nothing"}`);
  if (process.env.NOTES) console.log("   notes:", notes.filter((n) => /lost|asked|here|route|gave/.test(n)).slice(0, 40).join("; "));
  if (process.env.NOTES && fs.existsSync(said)) console.log("   host:", fs.readFileSync(said).subarray(from).toString().split("\n").filter((l) => /packs/.test(l)).map((l) => l.replace(/ \/packs\/(\S{8})\S*/, " $1")).slice(0, 40).join("; "));
  await close();
}
console.log(`${browser}: ${good} of ${times}`);
process.exit(0);
