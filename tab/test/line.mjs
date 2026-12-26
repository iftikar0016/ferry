// Asks a host for one byte of each of the demo's packs, over and over, and says which answers were slow. No browser is in it.
//
//   node line.mjs ADDRESS MINUTES
import { execFile } from "node:child_process";
const [address, minutes] = process.argv.slice(2), end = Date.now() + minutes * 60000, slow = [];
const page = await fetch(address + "packs.txt").then((answer) => answer.ok ? answer.text() : ""), packs = page.trim().split(/\s+/).filter(Boolean);
const ask = (pack, range) => new Promise((done) => {
  const since = Date.now();
  execFile("curl", ["-sS", "-m", "75", ...(range ? ["-r", range] : []), "-o", "/dev/null", "-D", "-", `${address}packs/${pack}`], (error, out) => {
    const took = Date.now() - since, said = (name) => new RegExp(`^${name}: (.*)`, "im").exec(out)?.[1].trim();
    done({ took, line: `${new Date(since).toISOString().slice(11, 19)} ${pack.slice(0, 12)} ${range ?? "all"} ${took} ms ${out.split("\r\n")[0]} ${said("x-served-by")} ${said("x-cache")} age ${said("age")} ${error ? error.message.split("\n")[1] : ""}` });
  });
});
let asked = 0, misses = 0;
while (Date.now() < end) {
  for (const { took, line } of await Promise.all(packs.map((pack) => ask(pack, "0-0")))) { asked++; if (/MISS/.test(line)) misses++; if (took > 2500) console.log("   slow:", line); }
  await new Promise((done) => setTimeout(done, 1000));
}
console.log(`line: ${asked} answers, ${misses} of them not from the cache`);
