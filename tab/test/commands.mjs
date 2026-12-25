// Runs a list of commands in the machine of a link, and compares every answer with the real machine's.
//
//   node commands.mjs PAGE FOLDER LINK LIST [REAL.json]       in the tab's own code, run by Node
//   node commands.mjs chrome ADDRESS LIST [REAL.json]         in the page itself, open in a real browser (driver.mjs)
//
// REAL.json is what server.mjs wrote: { "command": { "how": 0, "text": "…", "errors": "" } }.
import fs from "node:fs";
import { PROMPT, drive } from "./driver.mjs";
import { open } from "./in-node.mjs";

const words = process.argv.slice(2), browser = /^http/.test(words[1]);
const [list, real] = words.slice(browser ? 2 : 3);
// PART=2/4 runs the second of four shares of the list's groups, so that four runs side by side do them all.
const [share, shares] = (process.env.PART ?? "1/1").split("/").map(Number);
const commands = fs.readFileSync(list, "utf8").replace(/^#.*\n/gm, "").split(/\n\n+/).filter((_, group) => group % shares === share - 1)
  .flatMap((group) => group.split("\n").filter(Boolean));
const answers = real ? JSON.parse(fs.readFileSync(real)) : {};
const machine = browser ? await inBrowser(words[0], words[1]) : await open(...words.slice(0, 3));

/** The machine as the page has it: a command goes the way the page's own go, and the page's own shell stays open. */
async function inBrowser(name, address) {
  const page = await drive(name)(address);
  await page.until("shell", PROMPT);
  console.log(`in ${page.is}`);
  return {
    output: (command) => page.later(`Promise.race([ferry.output(${JSON.stringify(command)}), new Promise((late) => setTimeout(late, 240000, { how: "no answer in 240 s", text: "", errors: "" }))]).then(done);`),
    close: page.close,
  };
}
let same = 0, other = 0;
for (const command of commands) {
  const since = performance.now(), got = await machine.output(["bash", "-c", command]);
  const took = ((performance.now() - since) / 1000).toFixed(1).padStart(6), want = answers[command];
  const good = !want || (want.how === got.how && want.text === got.text && want.errors === got.errors);
  good ? same++ : other++;
  console.log(`${want ? (good ? "same " : "OTHER") : "     "} ${took} s  ${command.slice(0, 110)}`);
  if (!good) console.log(`      server ${JSON.stringify(want).slice(0, 700)}\n      tab    ${JSON.stringify(got).slice(0, 700)}`);
  else if (!want || process.env.SHOW) console.log((got.text + got.errors).slice(0, 300), `[${got.how}]`);
}
console.log(`${same} the same, ${other} not, of ${commands.length}`);
await machine.close();
process.exit(other ? 1 : 0);
