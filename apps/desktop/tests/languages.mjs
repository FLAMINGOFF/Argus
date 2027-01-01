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
  async function checkImportIssue(english) {
    await page
      .locator("aside")
      .getByRole("button", { name: english ? "Import data" : "导入资料" })
      .click();
    await page
      .getByLabel(english ? /^Format/ : /^资料格式/)
      .selectOption("device_csv");
    await click(english ? "Paste text" : "粘贴文本");
    await page
      .locator("dialog textarea")
      .fill(
        "asset,product,platform,version,collected_at,coverage,scope,critical\n" +
          "lab-red,Lumen Memo,linux,1.2.10,2025-09-02T07:00:00Z,complete,deployed,true\n" +
          "wrong,column,count\n",
      );
    await click(english ? "Preview import" : "预览导入");
    const row = page
      .locator("dialog .notice p")
      .filter({ hasText: "invalid_row" });
    const text = await row.innerText();
    assert.match(text, /#3 .*invalid_row/);
    assert(text.includes(english ? "Check the column count" : "核对列数"));
    await shot(english ? "quarantine-en" : "quarantine-zh");
    await page.keyboard.press("Escape");
    await page.getByRole("dialog").waitFor({ state: "detached" });
  }
  await checkImportIssue(true);
  await page.locator("nav").getByRole("button", { name: "Settings" }).click();
  await page.getByLabel("Language").selectOption("zh-CN");
  await click("Save preferences");
  await see("保存偏好");
  await checkImportIssue(false);
  assert.deepEqual(errors, []);
  assert.deepEqual(external, []);
  console.log(
    "PASS launcher English and Chinese demo replay, verified fix, unknown zone UTC fallback, isolated workspace language preserved on reopen, localized import advice with row and code.",
  );
} catch (e) {
  console.error((await page.locator("body").innerText()).slice(0, 450));
  throw e;
} finally {
  proc.stdin.end();
  await browser.close();
}
