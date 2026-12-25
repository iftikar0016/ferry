// Opens a machine's page in a real browser, each time as one that has never seen it, and does what a visitor does.
//
//   node browser.mjs chrome|phone|firefox|safari|iphone ADDRESS [TIMES] [FOLDER]
//
// `phone` is Chrome as a phone has it, `iphone` Safari in Apple's simulator. Pictures go into FOLDER. Every line says how long it took.
import { PROMPT, SHELL, drive, wait } from "./driver.mjs";

const [browser, address, times = "1", folder = "."] = process.argv.slice(2), open = drive(browser);

/** One visit with a browser that has nothing kept. */
async function visit(number) {
  const { run, until, picture: draw, close, is } = await open(address), picture = (name) => draw(`${folder}/${browser}-${name}.png`);
  const press = (label) => until(`button "${label}"`, `const b = [...document.querySelectorAll("button")].find((b) => b.textContent.startsWith(${JSON.stringify(label)}) && !b.disabled); b?.click(); return !!b;`);
  try {
    const stood = await until("shell", PROMPT), fetched = await run(`return document.getElementById("fetched").textContent`);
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
      await until("answer to ps", `return /shop\\.js/.test(${SHELL})`);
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
    return `${is}: shell after ${took.shell} s with ${fetched}${took.shop ? `, its shop after ${took.shop} s` : ""}${took.again ? `, ${took.again}` : ""}`;
  } catch (error) { await picture("failed").catch(() => {}); throw error; }
  finally { await close(); }
}

let good = 0;
for (let number = 1; number <= +times; number++) {
  try { console.log(`${number}. well: ${await visit(number)}`); good++; } catch (error) { console.log(`${number}. FAILED: ${error.message}`); }
}
console.log(`${browser}: ${good} of ${times}`);
process.exit(good === +times ? 0 : 1);
