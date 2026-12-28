// Clients of a Redis, outside of its cluster, that stay connected while its machine goes into a browser tab and comes home.
//
//   node clients.mjs HOST PORT CLIENTS FILE UNTIL
//
// Each has one connection and never opens another. Over that it counts: every write adds one to a number of its own, and Redis
// answers with the new one. So a write that was confirmed and is lost shows in the very next answer, as a number that is too
// low. What they have seen is in FILE, four times a second. When there is a file UNTIL, each asks for its number once more, and
// this ends: with 1 when a connection broke, or a confirmed write is lost or doubled.
import net from "node:net";
import fs from "node:fs";

const [host, port, many, file, until] = process.argv.slice(2);
/** A client whose answer takes longer than this is taken for lost. */
const PATIENCE = 60_000;
/** How long one waits between two writes, in milliseconds. */
const RESTS = 100;
const began = Date.now(), wait = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));

class Client {
  constructor(name) { Object.assign(this, { name: `try:client:${name}`, writes: 0, number: 0, lost: 0, doubled: 0, longest: 0, asked: 0, broke: null, said: "", hears: null }); }
  breaks(why) {
    this.broke ??= why;
    this.socket.destroy();
    this.hears?.(null);
  }
  async opens() {
    this.socket = net.connect(+port, host);
    this.socket.setNoDelay(true);
    this.socket.on("error", (error) => this.breaks(error.code ?? error.message));
    this.socket.on("close", () => this.breaks("the connection was closed"));
    this.socket.on("data", (data) => {
      this.said += data;
      const end = this.said.indexOf("\r\n");
      // One question at a time, so there is never more than one answer. A number that is asked for comes in two lines.
      if (end < 0 || (this.said[0] === "$" && this.said[1] !== "-" && this.said.indexOf("\r\n", end + 2) < 0)) return;
      const lines = this.said.split("\r\n");
      this.said = "";
      this.hears?.(lines[0][0] === "$" ? lines[1] : lines[0]);
    });
    await new Promise((open) => { this.socket.once("connect", open); this.socket.once("close", open); });
  }
  async asks(words) {
    if (this.broke) return null;
    this.asked = Date.now();
    const late = setTimeout(() => this.breaks(`no answer in ${PATIENCE / 1000} s`), PATIENCE);
    const answer = await new Promise((hears) => { this.hears = hears; this.socket.write(words + "\r\n"); });
    clearTimeout(late);
    this.hears = null;
    if (answer !== null) this.longest = Math.max(this.longest, Date.now() - this.asked);
    this.asked = 0;
    return answer;
  }
  /** What the number has to be, and what it is. */
  compares(is) {
    if (is < this.number) this.lost += this.number - is;
    if (is > this.number) this.doubled += is - this.number;
    this.number = is;
  }
  async counts() {
    await this.opens();
    // Whatever a number of that name was before.
    if (await this.asks(`DEL ${this.name}`) === null) return;
    while (!this.broke && !fs.existsSync(until)) {
      const answer = await this.asks(`INCR ${this.name}`);
      if (answer === null) return;
      if (!/^:\d+$/.test(answer)) return this.breaks(`Redis says ${answer.slice(0, 80)}`);
      this.writes++;
      this.number++;
      this.compares(+answer.slice(1));
      await wait(RESTS);
    }
    const last = await this.asks(`GET ${this.name}`);
    if (last !== null) this.compares(+last);
  }
}

const clients = Array.from({ length: +many }, (_, name) => new Client(name)), sum = (of) => clients.reduce((all, client) => all + of(client), 0);
const now = (over = false) => ({
  clients: clients.length,
  connected: sum((client) => +!client.broke),
  writes: sum((client) => client.writes),
  lost: sum((client) => client.lost),
  doubled: sum((client) => client.doubled),
  longest: Math.max(...clients.map((client) => client.longest)),
  waiting: Math.max(...clients.map((client) => (client.asked ? Date.now() - client.asked : 0))),
  seconds: Math.round((Date.now() - began) / 1000),
  over,
  ...(clients.some((client) => client.broke) && { why: [...new Set(clients.map((client) => client.broke).filter(Boolean))] }),
});
const notes = (over) => { fs.writeFileSync(`${file}.new`, JSON.stringify(now(over))); fs.renameSync(`${file}.new`, file); };
const noting = setInterval(notes, 250);
await Promise.all(clients.map((client) => client.counts()));
clearInterval(noting);
notes(true);
const end = now(true);
console.log(JSON.stringify(end));
process.exit(end.connected === end.clients && !end.lost && !end.doubled && end.writes ? 0 : 1);
