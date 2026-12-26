// Opens a machine's page in a real browser, each time as one that has never seen it, and does what a visitor does.
//
//   node browser.mjs chrome|phone|firefox|safari|iphone ADDRESS [TIMES] [FOLDER]
//
// `phone` is Chrome as a phone has it, `iphone` Safari in Apple's simulator. Pictures go into FOLDER. Every line says how long it took.
import { PROMPT, SHELL, drive, wait } from "./driver.mjs";

const [browser, address, times = "1", folder = "."] = process.argv.slice(2), open = drive(browser);

/** One visit with a browser that has nothing kept. */
async function visit(number) {
  const { run, until, picture: draw, second, close, is } = await open(address), picture = (name) => draw(`${folder}/${browser}-${name}.png`);
  const press = (label) => until(`button "${label}"`, `const b = [...document.querySelectorAll("button")].find((b) => b.textContent.startsWith(${JSON.stringify(label)}) && !b.disabled); b?.click(); return !!b;`);
  try {
    const stood = await until("shell", PROMPT), fetched = await run(`return document.getElementById("fetched").textContent`);
    if (number === 1) console.log("   drawn:", await run(`const at = (e) => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map(Math.round).join(" "); }; return JSON.stringify({ window: [innerWidth, innerHeight, scrollY, visualViewport?.scale], body: at(document.body), h1: at(document.querySelector("h1")), about: at(document.getElementById("about")), views: at(document.getElementById("views")), by: at(document.getElementById("by")), dvh: CSS.supports("height", "100dvh"), seen: document.visibilityState })`));
    const took = { shell: (stood / 1000).toFixed(1) };
    if (stood > 6000) console.log("   a slow shell:", await run(`const n = performance.getEntriesByType("navigation")[0], ms = (list) => list.map((t) => Math.round(t)).join(" "); return JSON.stringify({ page: ms([n.fetchStart, n.domainLookupStart, n.domainLookupEnd, n.connectStart, n.connectEnd, n.requestStart, n.responseStart, n.responseEnd, n.domInteractive, n.loadEventEnd]) + " " + n.nextHopProtocol, files: performance.getEntriesByType("resource").map((e) => [e.name.split("/").pop(), ms([e.startTime, e.connectStart, e.connectEnd, e.requestStart, e.responseStart, e.responseEnd]), e.nextHopProtocol].join(" ")), notes: ferry.notes.map((n) => n.join(" ")) })`));
    if (number === 1) await picture("shell");
    if (await run(`return !!document.querySelector("#tries button")`)) {
      await press("Buy something");
      const inside = `document.querySelector(".view:not([hidden]) iframe")?.contentDocument`;
      took.shop = ((await until("shop", `return /-/.test(${inside}?.getElementById("badge")?.textContent ?? "") && performance.now()`)) / 1000).toFixed(1);
      if (took.shop - took.shell > 10) console.log("   a slow shop:", await run(`return JSON.stringify([performance.now() | 0, ferry.asks.slice(0, 40).map((a) => a.join(" ")), ferry.notes])`));
      await run(`${inside}.querySelector("[data-what]").click()`);
      await until("order of mine", `return !!${inside}?.querySelector("tr.you")`);
      if (number === 1) await picture("shop");
      const ahead = await run(`return ferry.notes.filter(([what]) => what === "pages given ahead").map(([, many]) => many)`);
      if (number === 1) console.log("   pages given ahead:", ahead.join(" and "));
      if (ahead.length < 2 || ahead.includes(0)) throw new Error(`what was learned did not reach the machine: ${ahead}`);
      await press("See what runs");
      await until("answer to ps", `return /MainThread} node/.test(${SHELL})`);
      if (number === 1) {
        await picture("ps");
        await press("Break it");
        await until("broken shell", `return /not found|No such file/.test(${SHELL})`);
        await run("location.reload()");
        await wait(1000);
        await until("shell after a reload", PROMPT);
        await press("Buy something");
        await until("shop after a reload", `return /-/.test(${inside}?.getElementById("badge")?.textContent ?? "")`);
        took.again = "whole after it was broken and loaded again";
      }
    }
    if (number === 2 && browser !== "iphone") {
      // Two tabs with the same machine are two machines: what is bought in one is not in the other.
      const inside = `document.querySelector(".view:not([hidden]) iframe")?.contentDocument`, mine = `return ${inside}?.querySelector(".now")?.innerText ?? ""`;
      await press("Buy something");
      const back = await second();
      await until("second shell", PROMPT);
      await press("Buy something");
      await until("second shop", `return /-/.test(${inside}?.getElementById("badge")?.textContent ?? "")`);
      for (let times = 0; times < 3; times++) { await run(`${inside}.querySelector("[data-what]").click()`); await wait(1500); }
      await until("orders in the second tab", `return ${inside}.querySelectorAll("tr.you").length >= 3`);
      await back();
      await wait(2500);
      const here = await run(`return ${inside}.querySelectorAll("tr.you").length`);
      if (here > 1) throw new Error(`two tabs mix: ${here} orders of mine in the first, where I made one`);
      took.again = "a second tab is a machine of its own";
    }
    return `${is}: shell after ${took.shell} s with ${fetched}${took.shop ? `, its shop after ${took.shop} s` : ""}${took.again ? `, ${took.again}` : ""}`;
  } catch (error) {
    console.log("   asked of the shop:", await run(`return JSON.stringify([ferry.asks.slice(-20), ferry.notes.map((n) => n.join(" ")).slice(-40), [...document.querySelectorAll("iframe")].map((f) => [f.src, f.contentDocument?.URL, f.contentDocument?.body?.innerText?.slice(0, 200)]), !!navigator.serviceWorker?.controller])`).catch((e) => e.message));
    // What the machine itself says: whether a program of its died, and of what.
    await run(`window.told = ""; ferry.output(["/bin/sh", "-c", "dmesg | tail -c 1500; ps; cat /proc/1/status | head -4; cat /proc/1/stack /proc/1/wchan"]).then(({ text }) => { window.told = text || "nothing"; }); return 1`).catch(() => {});
    for (let i = 0; i < 40 && !(await run("return window.told").catch(() => "")); i++) await wait(500);
    console.log("   the machine says:", String(await run("return window.told").catch((e) => e.message)).replace(/command=\[.*?\] ?/gs, "").slice(-1800));
    await picture("failed").catch(() => {}); throw error; }
  finally { await close(); }
}

let good = 0;
for (let number = 1; number <= +times; number++) {
  try { console.log(`${number}. well: ${await visit(number)}`); good++; } catch (error) { console.log(`${number}. FAILED: ${error.message}`); }
}
console.log(`${browser}: ${good} of ${times}`);
process.exit(good === +times ? 0 : 1);
