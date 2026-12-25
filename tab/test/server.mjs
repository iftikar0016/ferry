// What a real machine answers to a list of commands, for commands.mjs to compare with. It has landed from the very link the
// tab opens, under another name, which its answers are given without.
//
//   node server.mjs MACHINE CALLED NAME LIST > REAL.json      in a cluster, with vx: the machine's id, what it is called
//                                                             here, and what it was called when it was pushed
import { spawnSync } from "node:child_process";
import fs from "node:fs";

const [machine, called, name, list] = process.argv.slice(2), all = {};
for (const command of fs.readFileSync(list, "utf8").split("\n").filter((line) => line.trim() && !line.startsWith("#"))) {
  const { status, stdout, stderr } = spawnSync("vx", ["machine", "exec", machine, "--", "bash", "-c", command], { timeout: 120000, maxBuffer: 1 << 26 });
  const plain = (bytes) => bytes.toString().replaceAll(called, name);
  all[command] = { how: status, text: plain(stdout), errors: plain(stderr) };
}
console.log(JSON.stringify(all));
