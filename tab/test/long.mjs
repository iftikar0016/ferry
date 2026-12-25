// Lets the machine of a link go on for a long time and asks it something small all the while. What its kernel says is
// shown: a fault that comes only after minutes, such as a timer that finds something amiss, is found here.
//
//   PACE=20 node long.mjs PAGE FOLDER LINK MINUTES       twenty minutes of the machine's take one
import { open } from "./in-node.mjs";

const [page, folder, link, minutes] = process.argv.slice(2), notes = new Set();
let off = false;
const machine = await open(page, folder, link, { heard: (message) => {
  if (message.what === "console") process.stdout.write(Buffer.from(message.bytes));
  if (message.what === "note") notes.add(message.words);
  if (message.what === "off" || message.what === "failed") off = true;
} });
const up = async () => { const { how, text } = await machine.output(["/bin/sh", "-c", "cat /proc/uptime"], { most: 20 }); return how === 0 ? parseFloat(text) : null; };
const began = await up();
let now = began, answers = 0;
while (!off && now !== null && now - began < minutes * 60) {
  now = await up();
  answers++;
  await new Promise((done) => setTimeout(done, 200));
}
const good = !off && now !== null;
console.log(`${good ? "well" : "GONE"} after ${((now ?? NaN) - began) / 60 | 0} minutes of its own and ${answers} answers; ${[...notes].join("; ")}`);
process.exit(good ? 0 : 1);
