import { harness } from "./harness.mjs";
import { strict as assert } from "node:assert";

const { proc, shot, click, see, browser, page, errors, external } =
  await harness();

async function verify(lang, expected) {
  await page
    .locator(".event-head code")
    .filter({ hasText: "SC-042" })
    .first()
    .waitFor();
  assert.equal(await page.locator("html").getAttribute("lang"), lang);
  await see(expected);
}
try {
  await page.goto("https://argus.localhost/");
  await click("English");
  await click(/Explore demo/);
  await verify("en", "macOS needs an update to 4.8.4");
  await see("1 origin");
  assert(!(await page.locator(".detail").innerText()).includes("1 origins"));
  await shot("demo-english");
  await click("Back to latest");
  await see("Fix verified");
  await click("Switch workspace");
  // Simulate an older WebView missing a zone accepted by the Rust service.
  await page.evaluate(() => {
    window.originalFormatter = Intl.DateTimeFormat;
    Intl.DateTimeFormat = new Proxy(Intl.DateTimeFormat, {
      construct(target, args) {
        if (args[1]?.timeZone) throw new RangeError("Unrecognized zone");
        return Reflect.construct(target, args);
      },
    });
  });
  await click(/体验演示/);
  await verify("zh-CN", "仅 macOS 需要升级到 4.8.4");
  assert.match(
    await page.locator(".timeline-list time").first().innerText(),
    /T\d\d:\d\d:\d\d\.\d{3}Z$/,
  );
  await page.evaluate(() => {
    Intl.DateTimeFormat = window.originalFormatter;
    delete window.originalFormatter;
  });
  await click("切换工作区");
  await click("English");
  await click(/Create a local workspace/);
  await page.locator("form input").fill("Local lab");
  await click("Create and open");
  await see("Start with your first advisory");
  await click("Switch workspace");
  await click(/Local lab/);
  await see("Start with your first advisory");
  assert.deepEqual(errors, []);
  assert.deepEqual(external, []);
  console.log(
    "PASS launcher English and Chinese demo replay, verified fix, unknown zone UTC fallback, isolated workspace language preserved on reopen.",
  );
} catch (e) {
  console.error((await page.locator("body").innerText()).slice(0, 450));
  throw e;
} finally {
  proc.stdin.end();
  await browser.close();
}
