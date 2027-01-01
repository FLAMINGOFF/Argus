import { harness } from "./harness.mjs";
import { readFileSync } from "node:fs";
import { once } from "node:events";
import { strict as assert } from "node:assert";

const script = readFileSync("src-tauri/src/selfcheck.js", "utf8");
const h = await harness();
const { page, browser, proc, external, errors } = h;
try {
  for (const reopen of [false, true]) {
    await page.goto("https://argus.localhost/");
    await page.evaluate((reopen) => {
      // Simulate a WebView that defers a background page's short timers.
      // Rendering and IPC continue independently of the throttled timers.
      const timer = window.setTimeout.bind(window);
      window.setTimeout = (fn, delay, ...args) => {
        if (delay === 50 && document.querySelector("main .columns select"))
          return timer(fn, 15100, ...args);
        return timer(fn, delay, ...args);
      };
      const native = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.invoke = async (op, args) => {
        if (op === "finish_install_check") {
          window.installResult = args;
          return;
        }
        const request = args.input.op;
        const result = await native(op, args);
        // Delay the empty initial index, then load the persisted report slowly.
        if (request === "report_index" && !reopen && !result.items.length)
          await new Promise((done) => setTimeout(done, 350));
        if (request === "report" && reopen)
          await new Promise((done) => setTimeout(done, 150));
        return result;
      };
    }, reopen);
    await page.evaluate(
      "(()=>{" + script + "\nreturn runInstallationCheck(" + reopen + ");})()",
    );
    const check = await page.evaluate(() => window.installResult);
    assert.equal(check.step, 9);
    assert.ok(check.probe >= 9);
  }
  assert.deepEqual(external, []);
  assert.deepEqual(errors, []);
  console.log(
    "PASS native installation script, first open and reopen with delayed report index and detail over real application IPC.",
  );
} catch (error) {
  await h.shot("selfcheck-failure").catch(() => {});
  console.error(await page.evaluate(() => window.installResult));
  throw error;
} finally {
  await browser.close();
  const result = once(proc, "exit");
  proc.stdin.end();
  assert.deepEqual(await result, [0, null]);
}
