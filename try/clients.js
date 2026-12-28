// Shows on the page of a visit how the clients outside are. They say it themselves, on the server's side (clients.mjs): this
// page only shows it, and counts what was written while the machine was here.
const at = (id) => document.getElementById(id), number = (n) => n.toLocaleString("en");
const clock = (seconds) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
let last = null, missed = 0, from = null, here = 0;

const words = {
  asks: () => "The server still runs on its own computer.",
  comes: () => "The server is being copied into this tab, while it works for its clients.",
  runs: () => "The server is in this tab. Your browser does the writes below, for clients that are connected from outside. In the shell, redis-cli monitor shows each one as it comes.",
  leaves: () => "The server is on its way home.",
  home: (now) => `The server is home again. ${now.connected === now.clients ? `The same ${now.clients} clients are still connected` : `${now.connected} of ${now.clients} clients are still connected`}, and ${now.lost ? `${number(now.lost)} confirmed writes are lost` : "no confirmed write is lost"}.`,
  over: () => "The visit is over. The server goes on at its own computer.",
};

async function asks() {
  const state = window.visit?.state ?? "asks";
  try {
    const answer = await fetch("/numbers");
    if (!answer.ok) throw new Error(answer.status);
    last = await answer.json();
    missed = 0;
  } catch { missed++; }
  if (!last?.clients) return;
  if (state === "runs" && from === null) from = last.writes;
  if (from !== null && (state === "runs" || state === "leaves")) here = last.writes - from;
  at("clients-now").textContent = missed > 5 ? "The computer that ran the server does not answer any more: its time is over, or the line is cut. This is what it said last." : words[state](last);
  at("clients-open").textContent = `${last.connected} of ${last.clients}`;
  at("clients-writes").textContent = number(last.writes);
  at("clients-here").textContent = number(here);
  at("clients-lost").textContent = number(last.lost);
  at("clients-longest").textContent = `${(last.longest / 1000).toFixed(2)} s`;
  at("clients-left").textContent = state === "home" || state === "over" ? "it is home" : clock(last.left);
  at("clients").dataset.good = last.connected === last.clients && !last.lost && !last.doubled;
}
asks();
setInterval(asks, 500);
