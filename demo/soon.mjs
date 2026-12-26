// Visits a machine's page in real Chrome a few times, as a visitor does, and lays the pieces that the machine had to wait for
// one by one into files beside it: those before its shell is open, those until its first site is, and those after. `about.json` says what is in them, and
// the page fetches them ahead. On a bad line each piece that is waited for by itself can take many seconds.
//
//   node soon.mjs SITE       SITE: a folder made by make.sh, with the page in it
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { PROMPT, drive, wait } from "../tab/test/driver.mjs";

const site = process.argv[2], file = path.join(site, "about.json"), about = JSON.parse(fs.readFileSync(file)), VISITS = 5, port = 8300;
delete about.soon;
fs.writeFileSync(file, JSON.stringify(about));
const host = spawn("node", [fileURLToPath(new URL("../tab/test/host.mjs", import.meta.url)), site, port], { stdio: "ignore" });
process.on("exit", () => host.kill());
await wait(1000);

const open = drive("chrome"), counts = [new Map(), new Map(), new Map()];
let packs;
for (let visit = 0; visit < VISITS; visit++) {
  const { run, until, close } = await open(`http://localhost:${port}/`);
  const press = (label) => until(`button "${label}"`, `const b = [...document.querySelectorAll("#tries button")].find((b) => b.textContent.startsWith(${JSON.stringify(label)}) && !b.disabled); b?.click(); return !!b;`);
  await until("shell", PROMPT);
  await wait(700);
  const ends = [await run("return ferry.wanted.length")];
  for (const { label, port: shows, type } of about.tries) {
    if (type && /\brm\b/.test(type)) continue;
    await press(label);
    if (shows) {
      const inside = `document.querySelector(".view:not([hidden]) iframe")?.contentDocument`;
      await until("its site", `return !!${inside}?.querySelector("button, a, h1")`);
      // What the machine does by itself in its next seconds belongs to it: on a slow line that is when the site is waited for.
      await wait(5000);
      ends[1] ??= await run("return ferry.wanted.length");
      await run(`${inside}.querySelector("button")?.click()`);
    }
    await wait(2500);
  }
  await wait(3000);
  const wanted = await run("return ferry.wanted");
  packs = await run("return ferry.packs");
  for (const which of [0, 1, 2]) for (const key of new Set(wanted.slice(ends[which - 1] ?? 0, ends[which]).map((one) => one.join()))) counts[which].set(key, (counts[which].get(key) ?? 0) + 1);
  await close();
}

about.soon = counts.map((of, which) => {
  // Until its first site is open every piece counts. After that, what only one visit needed may as well be fetched then.
  const list = [...of].filter(([key, times]) => times > (which < 2 ? 0 : 1) && !counts.slice(0, which).some((before) => before.has(key))).map(([key]) => key.split(",").map(Number)).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const bytes = Buffer.concat(list.map(([pack, from, size]) => { const fd = fs.openSync(path.join(site, "packs", packs[pack])), some = Buffer.alloc(size); fs.readSync(fd, some, 0, size, from); fs.closeSync(fd); return some; }));
  // Named by what is in it, so that no cache can answer with that of another day.
  const name = `soon.${which}.${createHash("sha256").update(bytes).digest("hex").slice(0, 16)}`;
  fs.writeFileSync(path.join(site, name), bytes);
  console.log(`${name}: ${list.length} pieces, ${bytes.length} bytes; one visit alone needed ${[...of.values()].filter((times) => times === 1).length} others`);
  return { file: name, list };
});
fs.writeFileSync(file, JSON.stringify(about));
process.exit(0);
