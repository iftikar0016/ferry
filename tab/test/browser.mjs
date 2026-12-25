// Opens a machine's page in a real browser, each time as one that has never seen it, and does what a visitor does.
//
//   node browser.mjs chrome|phone|firefox|safari|iphone ADDRESS [TIMES] [FOLDER]
//
// `phone` is Chrome as a phone has it, `iphone` Safari in Apple's simulator. The browsers are driven by the drivers they
// come with, over WebDriver, so nothing else is needed. Pictures go into FOLDER. Every line says how long it took.
import { spawn } from "node:child_process";
import fs from "node:fs";

const [browser, address, times = "1", folder = "."] = process.argv.slice(2), port = 4400 + Math.floor(Math.random() * 500);
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const chrome = { browserName: "chrome", "goog:chromeOptions": { args: ["--headless=new", "--window-size=1280,860", "--no-sandbox"] } };
const kinds = {
  chrome: [["chromedriver", `--port=${port}`], chrome],
  phone: [["chromedriver", `--port=${port}`], { ...chrome, "goog:chromeOptions": { ...chrome["goog:chromeOptions"], mobileEmulation: { deviceMetrics: { width: 390, height: 844, pixelRatio: 3 }, userAgent: "Mozilla/5.0 (Linux; Android 16; Pixel 10) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36" } } }],
  firefox: [["geckodriver", "--port", `${port}`], { browserName: "firefox", "moz:firefoxOptions": { args: ["-headless", "--width=1280", "--height=860"] } }],
  safari: [["safaridriver", "-p", `${port}`], { browserName: "safari" }],
  iphone: [["safaridriver", "-p", `${port}`], { browserName: "safari", platformName: "iOS", "safari:useSimulator": true, "safari:deviceType": "iPhone" }],
};
const [[program, ...words], wanted] = kinds[browser];
const driver = spawn(program, words, { stdio: "ignore" });
process.on("exit", () => driver.kill());

async function call(method, path, body) {
  for (let tries = 0; ; tries++) {
    let answer;
    try { answer = await fetch(`http://127.0.0.1:${port}${path}`, { method, body: body && JSON.stringify(body), headers: { "content-type": "application/json" } }); }
    catch (error) { if (tries > 40) throw error; await wait(250); continue; }
    const { value } = await answer.json();
    if (value?.error) throw new Error(`${value.error}: ${String(value.message).split("\n")[0]}`);
    return value;
  }
}

/** One visit with a browser that has nothing kept. */
async function visit(number) {
  const { sessionId, capabilities } = await call("POST", "/session", { capabilities: { alwaysMatch: wanted } }), at = `/session/${sessionId}`;
  const run = (code) => call("POST", `${at}/execute/sync`, { script: code, args: [] });
  const until = async (what, code, most = 90) => {
    for (const end = Date.now() + most * 1000; ; await wait(50)) {
      const found = await run(code).catch((error) => { if (/no such|stale|navig/i.test(error.message)) return null; throw error; });
      if (found) return found;
      if (Date.now() > end) throw new Error(`no ${what} after ${most} s; the page says: ${await run("return document.body.innerText.slice(0, 600)")}`);
    }
  };
  const picture = async (name) => fs.writeFileSync(`${folder}/${browser}-${name}.png`, Buffer.from(await call("GET", `${at}/screenshot`), "base64"));
  const press = (label) => until(`button "${label}"`, `const b = [...document.querySelectorAll("button")].find((b) => b.textContent.startsWith(${JSON.stringify(label)}) && !b.disabled); b?.click(); return !!b;`);
  const shell = `[...document.querySelectorAll(".view .terminal")].at(-1)?.innerText ?? ""`, prompt = `return /[#$] /.test(${shell}) && performance.now()`;
  try {
    await call("POST", `${at}/timeouts`, { script: 30000, pageLoad: 60000 });
    await call("POST", `${at}/url`, { url: address });
    const stood = await until("shell", prompt), fetched = await run(`return document.getElementById("fetched").textContent`);
    const took = { shell: (stood / 1000).toFixed(1) };
    if (number === 1) await picture("shell");
    if (await run(`return !!document.querySelector("#tries button")`)) {
      await press("Buy something");
      const inside = `document.querySelector(".view:not([hidden]) iframe")?.contentDocument`;
      took.shop = ((await until("shop", `return /-/.test(${inside}?.getElementById("badge")?.textContent ?? "") && performance.now()`)) / 1000).toFixed(1);
      await run(`${inside}.querySelector("[data-what]").click()`);
      await until("order of mine", `return !!${inside}?.querySelector("tr.you")`);
      if (number === 1) await picture("shop");
      await press("See what runs");
      await until("answer to ps", `return /shop\\.js/.test(${shell})`);
      if (number === 1) {
        await picture("ps");
        await press("Break it");
        await until("broken shell", `return /not found|No such file/.test(${shell})`);
        await run("location.reload()");
        await wait(1000);
        await until("shell after a reload", prompt);
        await press("Buy something");
        await until("shop after a reload", `return /-/.test(${inside}?.getElementById("badge")?.textContent ?? "")`);
        took.again = "whole after it was broken and loaded again";
      }
    }
    return `${capabilities.browserName} ${capabilities.browserVersion} on ${capabilities.platformName}: shell after ${took.shell} s with ${fetched}${took.shop ? `, its shop after ${took.shop} s` : ""}${took.again ? `, ${took.again}` : ""}`;
  } catch (error) { await picture("failed").catch(() => {}); throw error; }
  finally { await call("DELETE", at).catch(() => {}); }
}

let good = 0;
for (let number = 1; number <= +times; number++) {
  try { console.log(`${number}. well: ${await visit(number)}`); good++; } catch (error) { console.log(`${number}. FAILED: ${error.message}`); }
}
console.log(`${browser}: ${good} of ${times}`);
process.exit(good === +times ? 0 : 1);
