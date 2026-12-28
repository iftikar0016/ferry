// The page with the button. Nothing is taken before it is pressed.
const at = (id) => document.getElementById(id), button = at("take"), number = (n) => n.toLocaleString("en");
const refuse = (words) => { button.disabled = true; at("note").textContent = words; };

async function asks() {
  try {
    const now = await (await fetch("/numbers")).json();
    if (now.writes) at("numbers").textContent = `${now.connected} of ${now.clients} clients are connected. ${number(now.writes)} of their writes were confirmed, ${number(now.lost)} are lost.`;
  } catch { /* It is asked again. */ }
}
asks();
setInterval(asks, 1000);
if (location.hash.length < 20) refuse("The end of the link is missing: copy all of it, also what is behind the # sign.");
button.onclick = async () => {
  button.disabled = true;
  button.textContent = "It comes…";
  const answer = await fetch(location.pathname, { method: "POST" }).catch(() => null);
  if (answer?.ok) return location.replace(`/${location.hash}`);
  button.textContent = "Take the server into this tab";
  refuse(answer?.status === 410 ? "Somebody was faster: this link works once. Start the workflow again for a server of your own." : "The computer does not answer. If its time is over, start the workflow again.");
};
