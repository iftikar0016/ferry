// Searches a pushed machine for what must not be given away: every piece of its memory, disks, processors' state and
// virtax's own files, and all the bill says. It opens the machine as a page does.
//
//   node search.mjs FOLDER NAME.KEY [WORDS]      WORDS: a file with one more thing to look for in each line, such as the
//                                                cluster's key; also found when written in base64, hex or UTF-16
//
// Says how often each kind was found and where, never the thing itself, and ends with 1 when there was any.
import fs from "node:fs";
import path from "node:path";
import { gunzipSync } from "node:zlib";

const [folder, open, words] = process.argv.slice(2), [name, key] = open.split(".");
const { instance: { exports: x } } = await WebAssembly.instantiate(gunzipSync(fs.readFileSync(path.join(folder, "page.z"))));
const hand = (...parts) => { const all = Buffer.concat(parts), at = x.room(all.length); new Uint8Array(x.memory.buffer).set(all, at); };
const answer = (at) => { const bytes = Buffer.from(new Uint8Array(x.memory.buffer, at || x.answer(), x.answered())); if (!at) throw new Error(bytes.toString()); return bytes; };

const kinds = {
  "a key of virtax's": /vxk_[0-9A-Za-z]{6,}/g,
  "a token of GitHub's": /\b(gh[pousr]_[0-9A-Za-z]{20,}|github_pat_[0-9A-Za-z_]{20,})/g,
  "a token of npm's": /\bnpm_[0-9A-Za-z]{30,}/g,
  "a key of Amazon's": /\b(AKIA|ASIA)[0-9A-Z]{16}\b/g,
  "a key of Google's": /\bAIza[0-9A-Za-z_-]{35}/g,
  "a token of Slack's": /\bxox[abposr]-[0-9A-Za-z-]{10,}/g,
  "a signed web token": /\beyJ[0-9A-Za-z_-]{10,}\.eyJ[0-9A-Za-z_-]{10,}\.[0-9A-Za-z_-]{10,}/g,
  "a private key": /-----BEGIN [A-Z ]*PRIVATE KEY-----\s+[0-9A-Za-z+/=]{20,}/g,
  "a home folder of a Mac": /\/Users\/[a-z]+/g,
  "a home folder of a server": /\/home\/(runner|ubuntu|debian|admin|ec2-user|atlas)\b/g,
  "a password in an address": /\b[a-z]+:\/\/[^\s/:@"'<>${}]{1,40}:[^\s/:@"'<>${}]{4,60}@[a-z0-9.-]+\.[a-z]{2,}/g,
};
const literal = (text) => new RegExp(text.replace(/[^0-9A-Za-z]/g, (c) => `\\x${c.charCodeAt(0).toString(16).padStart(2, "0")}`), "gi");
(words ? fs.readFileSync(words, "utf8").split("\n").map((line) => line.trim()).filter(Boolean) : []).forEach((word, i) => {
  const bytes = Buffer.from(word), says = `word ${i + 1} of the list (${word.length} letters)`;
  kinds[says] = literal(word);
  if (word.length < 6) return;
  kinds[`${says}, in UTF-16`] = literal(Buffer.from(word, "utf16le").toString("latin1"));
  kinds[`${says}, in hex`] = literal(bytes.toString("hex"));
  // In base64 a text looks different by where it begins; its middle is the same for each of the three.
  for (const skip of [0, 1, 2]) {
    const middle = Buffer.concat([Buffer.alloc(skip), bytes]).toString("base64").slice(skip ? 4 : 0, -4);
    // Fewer letters than this turn up by chance.
    if (middle.length >= 8) kinds[`${says}, in base64, ${skip}`] = new RegExp(middle.replace(/[+/]/g, "\\$&"), "g");
  }
});

/** What was looked at and is nobody's: examples in npm's own help, and the link to Ferry. */
const known = [/\/Users\/claudia\/projects\/my-cool-pkg/, /"\/Users\/[a-z]+\/(a\/)?b\/a\/z"/, /password@hostname\.com/, /https:\/\/github\.com\/[\w-]+\/ferry/];

const found = new Map();
let searched = 0;
function look(where, bytes) {
  const text = bytes.toString("latin1");
  for (const [kind, is] of Object.entries(kinds)) {
    if (is.source === "(?:)") continue;
    for (const { index, 0: { length } } of text.matchAll(is)) {
      const near = text.slice(Math.max(0, index - 60), index + length + 40);
      if (known.some((one) => one.test(near))) continue;
      const one = found.get(kind) ?? { times: 0, in: new Map() };
      one.times++;
      const around = text.slice(Math.max(0, index - 40), index).replace(/[^\x20-\x7e]/g, ".") + `[${length}]` + text.slice(index + length, index + length + 25).replace(/[^\x20-\x7e]/g, ".");
      if (!one.in.has(where)) one.in.set(where, []);
      if (one.in.get(where).length < 3) one.in.get(where).push(around);
      found.set(kind, one);
    }
  }
}

const bill = fs.readFileSync(path.join(folder, `${name}.bill`));
hand(Buffer.from(key), bill);
const front = JSON.parse(answer(x.unlock(key.length)).toString());
hand(bill.subarray(front.size));
answer(x.rest());
look("the bill", Buffer.from(JSON.stringify(front)));
for (const file of fs.readdirSync(folder, { withFileTypes: true })) if (file.isFile() && !/\.(bill|z)$/.test(file.name)) look(`the file ${file.name}`, fs.readFileSync(path.join(folder, file.name)));
const packs = front.head.packs.map(({ digest }) => fs.readFileSync(path.join(folder, "packs", digest)));
front.parts.forEach((part, number) => {
  const rows = answer(x.pieces(number)), where = `${part.kind} ${part.name}`.trim();
  let last = -2, tail = Buffer.alloc(0);
  for (let i = 0; i < rows.length; i += 16) {
    const [at, pack, from, size] = [0, 4, 8, 12].map((k) => rows.readUInt32LE(i + k));
    hand(packs[pack].subarray(from, from + size));
    const plain = answer(x.piece(number, at));
    searched += plain.length;
    look(where, at === last + 1 ? Buffer.concat([tail, plain]) : plain);
    [last, tail] = [at, plain.subarray(-200)];
  }
});
console.log(`searched ${(searched / 1048576).toFixed(0)} MiB of ${front.head.machine.name}: ${front.parts.map((part) => `${part.kind} ${part.name}`.trim()).join(", ")}`);
console.log("the bill says of it:", JSON.stringify({ ...front.head, processor: front.head.processor.model, packs: front.head.packs.length, first: front.head.first?.length }));
for (const [kind, one] of found) for (const [where, examples] of one.in) console.log(`FOUND ${kind}, ${one.times} times, in ${where}: ${examples.join("  |  ")}`);
if (!found.size) console.log(`nothing found, of ${Object.keys(kinds).length} kinds`);
process.exit(found.size ? 1 : 0);
