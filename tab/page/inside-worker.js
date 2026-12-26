// Answers for the web servers inside the machines: what is asked of `~/PORT-PAGE/…` under this address goes to that port of
// the machine in that page, and comes back from there. Several pages can be open at once, each with a machine of its own.
//
// It has to do with nothing but those sites. It must not take over the page: the machine's worker stands still while it waits
// for a piece, and Firefox then lets that piece wait for this helper, and this helper for the worker, for a whole minute.
const top = new URL("./", location.href).pathname, scope = `${top}~/`;
self.addEventListener("install", () => self.skipWaiting());

/** The port and the path an address means, when it is one of these. */
const meant = (url) => {
  const { pathname, search, origin } = new URL(url);
  const found = origin === location.origin && pathname.startsWith(scope) && /^(\d+)-(\w+)(\/.*)?$/.exec(pathname.slice(scope.length));
  return found ? { port: +found[1], of: found[2], path: (found[3] ?? "/") + search } : null;
};

self.addEventListener("fetch", (event) => {
  const direct = meant(event.request.url);
  if (direct) { event.respondWith(answered(event.request, direct).catch(wrong)); return; }
  if (new URL(event.request.url).origin !== location.origin) return;
  // A site inside may ask for /style.css, as if it were at the top of its host: it is, on its port.
  const from = event.request.referrer && meant(event.request.referrer);
  if (from) { const { pathname, search } = new URL(event.request.url); event.respondWith(answered(event.request, { ...from, path: pathname + search }).catch(wrong)); }
});

const wrong = (error) => new Response(`The machine's answer did not come through: ${error?.message ?? error}\n`, { status: 502, headers: { "content-type": "text/plain; charset=utf-8" } });

async function answered(request, { port, of, path }) {
  const body = ["GET", "HEAD"].includes(request.method) ? null : new Uint8Array(await request.arrayBuffer());
  const pages = (await self.clients.matchAll({ type: "window", includeUncontrolled: true })).filter(({ url }) => new URL(url).origin === location.origin && new URL(url).pathname.startsWith(top) && !meant(url));
  // Each page is asked, and only the one that is meant answers.
  const answer = await new Promise((done) => {
    for (const page of pages) {
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = ({ data }) => done(data);
      page.postMessage({ ferry: "ask", port, of, path, method: request.method, headers: [...request.headers], body }, [port2]);
    }
    if (!pages.length) done(null);
    setTimeout(done, 40000, null);
  });
  // A page inside is asked for again by itself: the machine may only be waiting for a piece of its own.
  if (!answer) return new Response(`<!doctype html><meta charset="utf-8"><meta http-equiv="refresh" content="2"><p style="font:15px system-ui">The machine has not answered yet. It is asked again. (${pages.length} asked)</p>`, { status: 504, headers: { "content-type": "text/html; charset=utf-8" } });
  const headers = new Headers();
  for (const [name, value] of answer.headers) {
    let kept = value;
    if (name === "location") { const to = new URL(value, `http://localhost:${port}${path}`); if (to.hostname === "localhost") kept = `${scope}${to.port || port}-${of}${to.pathname}${to.search}`; }
    try { headers.append(name, kept); } catch { /* a header a browser does not take */ }
  }
  headers.set("cross-origin-embedder-policy", "require-corp");
  headers.set("cross-origin-resource-policy", "same-origin");
  return new Response([204, 304].includes(answer.status) ? null : answer.body, { status: answer.status, headers });
}
