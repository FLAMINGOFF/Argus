import { harness } from "./harness.mjs";
import { strict as assert } from "node:assert";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const { root, proc, shot, click, see, browser, page, errors, external } =
  await harness();
const sample = (path) =>
  readFileSync(resolve(root, "examples/quickstart", path), "utf8");
const nav = (name) => page.locator("nav").getByRole("button", { name }).click();
async function paste(format, data) {
  await page.locator("aside").getByRole("button", { name: "导入资料" }).click();
  await page.getByLabel(/^资料格式/).selectOption(format);
  await click("粘贴文本");
  await page.locator("dialog textarea").fill(data);
  await click("预览导入");
  await page.getByRole("dialog", { name: "确认导入" }).waitFor();
  await click("确认保存");
  await page.getByRole("dialog").waitFor({ state: "detached" });
}
const row = (name) => page.locator("main tbody tr").filter({ hasText: name });
async function check(name, state) {
  await row(name).getByText(state, { exact: true }).waitFor();
}
const event = (name) => page.locator(".event-row").filter({ hasText: name });
try {
  await page.goto("https://argus.localhost/");
  await click(/创建本地工作区/);
  await page.locator("form input").fill("离线练习");
  await click(/创建并进入/);
  await see("开始核对第一条公告");
  const first = sample("01-advisory.json");
  await paste("vendor", first);
  await paste("device_csv", sample("02-inventory.csv"));
  await nav(/处置任务/);
  await check("lab-red", "待处理");
  await check("lab-green", "待核实");
  await check("lab-blue", "已满足");
  assert((await row("lab-red").innerText()).includes("P1"));
  await shot("quickstart");
  await nav(/情报流/);
  await page.evaluate(() => {
    const request = window.argusTestRequest;
    window.liveDetailReads = [];
    window.argusTestRequest = (input) => {
      if (input.op === "detail" && !input.as_of)
        window.liveDetailReads.push(input.id);
      return request(input);
    };
  });
  await event("LumenLab").click();
  await see("lab-red 需要升级到 1.3.0，另有 1 项待核实");
  const currentId = await page.locator(".event-head code").textContent();
  assert.deepEqual(await page.evaluate(() => window.liveDetailReads), [
    currentId,
  ]);
  await nav(/处置任务/);
  await paste("device_csv", sample("03-follow-up.csv"));
  await check("lab-red", "已验证");
  await check("lab-blue", "已满足");
  await check("lab-green", "已满足");
  await paste("device_csv", sample("02-inventory.csv"));
  await check("lab-red", "已验证");
  await click("lab-red");
  await see("状态变化");
  await shot("quickstart-follow-up");
  await page.keyboard.press("Escape");
  const other = {
    ...JSON.parse(first),
    publisher: "AtlasLab",
    product: "Lumen Memo Pro",
    published_at: "2025-09-03T02:00:00Z",
    text: "A different fictional product. Minimum 9.8.0.",
    rules: [{ platform: "linux", fixed: "9.8.0" }],
  };
  await paste("vendor", JSON.stringify(other));
  await nav(/情报流/);
  const input = page.getByPlaceholder("关键词、公告编号或产品");
  await event("AtlasLab").waitFor();
  for (const q of ["灯塔", "Lumen Memo release", "LM-017"]) {
    await input.fill(q);
    await event("LumenLab").waitFor();
    await event("AtlasLab").waitFor();
  }
  await page.getByRole("button", { name: "筛选", exact: true }).click();
  const select = page.locator(".filter-slab select");
  await select.selectOption("vendor/LumenLab");
  await event("AtlasLab").waitFor({ state: "detached" });
  await event("LumenLab").waitFor();
  await page.getByLabel("产品", { exact: true }).fill("Lumen Memo");
  await page.getByLabel("发布起日").fill("2025-09-02");
  await page.getByLabel("早于").fill("2025-09-02");
  await see("没有符合条件的公告");
  await page.getByLabel("早于").fill("2025-09-03");
  await event("LumenLab").waitFor();
  await click("保存视图");
  await page.locator("dialog input").fill("灯塔复查");
  await page.locator("dialog button.primary").click();
  await see("灯塔复查");
  await click("清空筛选");
  await event("AtlasLab").waitFor();
  await event("LumenLab").waitFor();
  await click("灯塔复查");
  await event("AtlasLab").waitFor({ state: "detached" });
  await event("LumenLab").focus();
  await page.keyboard.press("Enter");
  await page
    .locator(".event-head code")
    .filter({ hasText: "LumenLab" })
    .waitFor();
  assert(!(await page.locator(".detail").innerText()).includes("9.8.0"));
  await shot("quickstart-filter");
  await page.keyboard.press("Escape");
  await page.locator(".event-head").waitFor({ state: "hidden" });
  assert.equal(await input.inputValue(), "LM-017");
  assert.equal(await select.inputValue(), "vendor/LumenLab");
  await click("清空筛选");
  await event("AtlasLab").waitFor();
  await event("LumenLab").waitFor();
  await page.locator(".event-row").first().focus();
  await page.keyboard.press("ArrowDown");
  assert(
    await page
      .locator(".event-row")
      .nth(1)
      .evaluate((b) => document.activeElement === b),
  );
  assert.deepEqual(errors, []);
  assert.deepEqual(external, []);
  console.log(
    "PASS Quick start files, three dispositions, follow-up and late reimport, two publishers with matching IDs, time + product + source filters, saved view, Enter/Escape and arrow navigation. No external requests.",
  );
} catch (e) {
  await shot("quickstart-failure");
  console.error((await page.locator("body").innerText()).slice(0, 1400));
  throw e;
} finally {
  proc.stdin.end();
  await browser.close();
}
