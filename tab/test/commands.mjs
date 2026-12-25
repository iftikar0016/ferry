// Runs a list of commands in the machine of a link, as a tab does, and compares every answer with the real machine's.
//
//   node commands.mjs PAGE FOLDER LINK LIST [REAL.json]     REAL.json: { "command": { "how": 0, "text": "…", "errors": "" } }, from a
//                                                           machine that was landed from the same link
import fs from "node:fs";
import { open } from "./in-node.mjs";

const [page, folder, link, list, real] = process.argv.slice(2);
// PART=2/4 runs the second of four shares of the list's groups, so that four runs side by side do them all.
const [share, shares] = (process.env.PART ?? "1/1").split("/").map(Number);
const commands = fs.readFileSync(list, "utf8").replace(/^#.*\n/gm, "").split(/\n\n+/).filter((_, group) => group % shares === share - 1)
  .flatMap((group) => group.split("\n").filter(Boolean));
const answers = real ? JSON.parse(fs.readFileSync(real)) : {};
const machine = await open(page, folder, link);
let same = 0, other = 0;
for (const command of commands) {
  const since = performance.now(), got = await machine.output(["bash", "-c", command]);
  const took = ((performance.now() - since) / 1000).toFixed(1).padStart(6), want = answers[command];
  const good = !want || (want.how === got.how && want.text === got.text && want.errors === got.errors);
  good ? same++ : other++;
  console.log(`${want ? (good ? "same " : "OTHER") : "     "} ${took} s  ${command.slice(0, 110)}`);
  if (!good) console.log(`      server [${want.how}]: ${(want.text + want.errors).slice(0, 500)}\n      tab    [${got.how}]: ${(got.text + got.errors).slice(0, 500)}`);
  else if (!want || process.env.SHOW) console.log((got.text + got.errors).slice(0, 300), `[${got.how}]`);
}
console.log(`${same} the same, ${other} not, of ${commands.length}`);
await machine.close();
process.exit(other ? 1 : 0);
