// Keeps one machine open in a real browser for real minutes, and asks it something every ten seconds.
//
//   node stay.mjs BROWSER ADDRESS MINUTES [COMMAND]       COMMAND answers with a number that has to grow each time
import { PROMPT, drive, wait } from "./driver.mjs";

const [browser, address, minutes, command = "cut -d. -f1 /proc/uptime"] = process.argv.slice(2);
const page = await drive(browser)(address);
const output = (shell) => page.later(`Promise.race([ferry.output(["/bin/sh", "-c", ${JSON.stringify(shell)}]), new Promise((late) => setTimeout(late, 60000, { how: "no answer in 60 s", text: "" }))]).then(done);`);
await page.until("shell", PROMPT);
const began = Date.now();
let last = -1, first, answers = 0, why = null;
while (!why && Date.now() - began < minutes * 60000) {
  const { how, text } = await output(command), number = parseFloat(text);
  if (how !== 0 || !(number > last)) why = `after ${((Date.now() - began) / 60000).toFixed(1)} minutes: ${how}, ${text.slice(0, 200)}, before it was ${last}`;
  first ??= number;
  last = number;
  answers++;
  await wait(10000);
}
if (!why) {
  const { text } = await output("dmesg 2>/dev/null | grep -v 'Command line' | grep -iwE 'kernel panic|oops|bug:|call trace|mce:|stall|stalls|stalled|lockup|hung' | tail -5");
  if (text.trim()) why = `its kernel says: ${text}`;
}
console.log(`${why ? "FAILED" : "well"} in ${page.is}, ${((Date.now() - began) / 60000).toFixed(1)} real minutes, ${answers} answers, from ${first} to ${last}; the page: ${await page.run(`return document.getElementById("line").textContent.slice(0, 120)`)} ${why ?? ""}`);
await page.close();
process.exit(why ? 1 : 0);
