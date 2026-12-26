// Drives a real browser by the driver it comes with, over WebDriver, so that nothing else is needed.
import { spawn } from "node:child_process";
import fs from "node:fs";

export const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const chrome = { browserName: "chrome", "goog:chromeOptions": { args: ["--headless=new", "--window-size=1280,860", "--no-sandbox", ...(process.env.CHROME_ARGS ?? "").split(" ").filter(Boolean)] } };
const kinds = {
  chrome: ["chromedriver", (port) => [`--port=${port}`], chrome],
  phone: ["chromedriver", (port) => [`--port=${port}`], { ...chrome, "goog:chromeOptions": { ...chrome["goog:chromeOptions"], mobileEmulation: { deviceMetrics: { width: 390, height: 844, pixelRatio: 3 }, userAgent: "Mozilla/5.0 (Linux; Android 16; Pixel 10) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36" } } }],
  firefox: ["geckodriver", (port) => ["--port", `${port}`], { browserName: "firefox", "moz:firefoxOptions": { args: ["-headless", "--width=1280", "--height=860"] } }],
  safari: ["safaridriver", (port) => ["-p", `${port}`], { browserName: "safari" }],
  iphone: ["safaridriver", (port) => ["-p", `${port}`], { browserName: "safari", platformName: "iOS", "safari:useSimulator": true, "safari:deviceType": "iPhone" }],
};

/** Starts the driver of `browser`. What it answers opens one after another, each with nothing kept from before. */
export function drive(browser) {
  const [program, words, wanted] = kinds[browser], port = 4400 + Math.floor(Math.random() * 500);
  const driver = spawn(program, words(port), { stdio: "ignore" });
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
  return async function open(address, { patience = 90 } = {}) {
    // A phone that has just started may not be ready for its first visitor: then no browser has opened, and no page was asked for.
    const begin = (tries) => call("POST", "/session", { capabilities: { alwaysMatch: wanted } }).catch((error) => {
      if (!tries) throw error;
      console.log("   the browser did not start:", error.message.slice(0, 120));
      return wait(5000).then(() => begin(tries - 1));
    });
    const { sessionId, capabilities } = await begin(4), at = `/session/${sessionId}`;
    const run = (code) => call("POST", `${at}/execute/sync`, { script: code, args: [] });
    const until = async (what, code, most = patience) => {
      for (const end = Date.now() + most * 1000; ; await wait(50)) {
        const found = await run(code).catch((error) => { if (/no such|stale|navig/i.test(error.message)) return null; throw error; });
        if (found) return found;
        if (Date.now() > end) throw new Error(`no ${what} after ${most} s; the page says: ${await run("return document.body.innerText.slice(0, 600)")}`);
      }
    };
    await call("POST", `${at}/timeouts`, { script: 300000, pageLoad: 60000 });
    await call("POST", `${at}/url`, { url: address });
    return {
      run, until, is: `${capabilities.browserName} ${capabilities.browserVersion} on ${capabilities.platformName}`,
      /** Runs code that calls `done` with its answer. */
      later: (code) => call("POST", `${at}/execute/async`, { script: `const done = arguments[arguments.length - 1]; ${code}`, args: [] }),
      picture: async (file) => fs.writeFileSync(file, Buffer.from(await call("GET", `${at}/screenshot`), "base64")),
      /** Opens the address in a second tab of the same browser and goes on there; answers a way back to the first. */
      second: async () => {
        const first = await call("GET", `${at}/window`), { handle } = await call("POST", `${at}/window/new`, { type: "tab" });
        await call("POST", `${at}/window`, { handle });
        await call("POST", `${at}/url`, { url: address });
        return () => call("POST", `${at}/window`, { handle: first });
      },
      close: () => call("DELETE", at).catch(() => {}),
    };
  };
}

/** Code that answers what stands in the shell that is open, and code that answers when its prompt stood. */
export const SHELL = `([...document.querySelectorAll(".view .terminal")].at(-1)?.innerText ?? "")`;
export const PROMPT = `return /[#$] /.test(${SHELL}) && performance.now()`;
