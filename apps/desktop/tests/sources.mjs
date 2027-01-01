import { harness } from "./harness.mjs";
import { strict as assert } from "node:assert";

const { proc, shot, click, see, browser, page, errors, external } =
  await harness({ sources: true });
const nav = (name) => page.locator("nav").getByRole("button", { name }).click();
const kev = page.locator(".source-row").filter({ hasText: "CISA KEV" });
const sync = kev.getByRole("button", { name: "同步", exact: true });
try {
  await page.goto("https://argus.localhost/");
  await click(/创建本地工作区/);
  await page.locator("form input").fill("同步回归");
  await click("创建并进入");
  await see("开始核对第一条公告");
  await nav(/数据源/);
  await kev.getByRole("button", { name: "配置" }).click();
  await page.getByLabel("启用定时获取").check();
  await page
    .locator("dialog")
    .getByRole("button", { name: "保存", exact: true })
    .click();
  await sync.waitFor();
  assert(await sync.isDisabled());
  await click("联网设置");
  await page.getByLabel(/允许联网/).check();
  await click("保存偏好");
  await see("设置已保存");
  await nav(/数据源/);
  await sync.click();
  await kev.getByRole("button", { name: "取消同步" }).click();
  await see("已取消同步，未提交的响应将丢弃。");
  await sync.waitFor();
  await nav(/今日概览/);
  await see("开始核对第一条公告");
  await nav(/数据源/);
  await sync.click();
  await see("同步完成 · 1");
  await sync.click();
  await kev.getByText(/来源限制请求频率/).waitFor();
  await shot("source-retry");
  await nav(/设置与诊断/);
  const panel = page
    .locator("section.settings .pane")
    .filter({ hasText: "同步与诊断" })
    .last();
  await panel.getByText(/等待重试/).waitFor();
  await panel.scrollIntoViewIfNeeded();
  assert((await panel.innerText()).includes("已完成"));
  assert((await panel.innerText()).includes("已取消"));
  await shot("source-jobs");
  await panel.getByRole("button", { name: "取消", exact: true }).click();
  await panel.getByText(/等待重试/).waitFor({ state: "hidden" });
  await nav(/情报流/);
  await page
    .locator(".event-row")
    .filter({ hasText: "CVE-2099-7002" })
    .waitFor();
  assert.equal(await page.locator(".event-row").count(), 1);
  assert.equal(await page.getByText("CVE-2099-7001").count(), 0);
  assert.deepEqual(errors, []);
  assert.deepEqual(external, []);
  console.log(
    "PASS controlled source UI / offline preflight / cancelled download discarded / commit / 429 / cancel queued retry / last good retained. Synthetic transport only.",
  );
} catch (e) {
  await shot("sources-failure");
  console.error((await page.locator("body").innerText()).slice(0, 1150));
  throw e;
} finally {
  proc.stdin.end();
  await browser.close();
}
