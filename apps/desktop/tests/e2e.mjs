import { record } from "./record.mjs";
import { harness } from "./harness.mjs";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { strict as assert } from "node:assert";
const {
  proc,
  root,
  out,
  shot,
  button,
  click,
  see,
  browser,
  page,
  errors,
  external,
} = await harness();
try {
  await page.goto("https://argus.localhost/");
  await button(/体验演示/).waitFor();
  await shot("launch");
  await click(/体验演示/);
  await see("仅 macOS 需要升级到 4.8.4");
  await shot("reopened");
  await click("展开图谱");
  await page.locator(".diagram").waitFor();
  await shot("graph");
  await page.locator(".graph-edge").first().locator("rect").click();
  await see("原始引用");
  await shot("edge");
  await page.keyboard.press("Escape");
  await page.locator(".graph-node").first().click();
  await click("表格");
  await page.locator(".graph-pane tbody tr").first().waitFor();
  await shot("graph-table");
  await click("事件详情");
  await see("仅 macOS 需要升级到 4.8.4");
  assert.equal(await page.locator(".detail tbody tr").count(), 2);
  await page.locator(".timeline-list button").first().click();
  await see("当前版本满足公告要求");
  assert(!(await page.locator(".detail").innerText()).includes("4.8.4"));
  await shot("first");
  await page.locator(".timeline-list button").nth(1).click();
  await see("3 篇转载");
  await page.locator(".timeline-list button").nth(2).click();
  await see("仅 macOS 需要升级到 4.8.4");
  await click(/对比版本/);
  await page.getByRole("dialog").waitFor();
  await shot("compare");
  await page.keyboard.press("Escape");
  await click("查看对应任务");
  await see("按优先级排序");
  await page
    .locator("main tbody tr")
    .first()
    .getByRole("button")
    .first()
    .click();
  await see("状态变化");
  assert.equal(await page.locator(".decision-form").count(), 0);
  assert(await button("导入资料").isDisabled());
  await page.keyboard.press("Escape");
  await click("事件详情");
  await click("返回最新");
  await see("已验证修复");
  await shot("verified");
  for (const width of [1180, 900, 390]) {
    await page.setViewportSize({ width, height: 820 });
    await shot("width-" + width);
    assert.equal(await page.evaluate(() => document.body.scrollWidth), width);
    const detail = await page.locator(".detail").boundingBox();
    assert(
      detail.x >= 0 && detail.x + detail.width <= width,
      "detail extends beyond viewport",
    );
  }
  await page.setViewportSize({ width: 1440, height: 920 });
  await page.keyboard.press("Control+k");
  const search = page.getByRole("dialog").locator("input");
  await search.waitFor();
  await page.keyboard.insertText("星橙");
  assert.equal(await search.inputValue(), "星橙");
  await page
    .getByRole("dialog")
    .getByText(/星橙云盘/)
    .first()
    .waitFor();
  await page.keyboard.press("Escape");
  await page.locator(".global-search").click();
  await page.keyboard.press("Escape");
  await page.locator(".global-search:focus").waitFor();
  await click(/安全简报/);
  const checkDay = async (day) => {
    const date = "2026-12-" + String(day).padStart(2, "0");
    await page.getByLabel(/截至时刻/).fill(date + "T08:00:00+11:00");
    await click("生成简报");
    await page
      .locator(".report small")
      .filter({ hasText: "daily/" + date + "/zh-CN" })
      .waitFor();
  };
  for (let i = 1; i <= 28; i++) await checkDay(i);
  await click("较早简报");
  await page
    .locator(".report small")
    .filter({ hasText: "daily/2026-12-03/" })
    .waitFor();
  assert.equal(await page.locator(".report-index button").count(), 3);
  await page.locator(".report-index button").last().click();
  await page
    .locator(".report small")
    .filter({ hasText: "daily/2026-12-01/" })
    .waitFor();
  const firstDigest = await page.locator(".report .break").innerText();
  await shot("archive-page");
  await click("较新简报");
  await page
    .locator(".report small")
    .filter({ hasText: "daily/2026-12-28/" })
    .waitFor();
  await checkDay(1);
  assert.equal(await page.locator(".report .break").innerText(), firstDigest);
  await click(/切换工作区/);
  await click(/创建本地工作区/);
  await page.locator("form input").fill("测试工作区");
  await click(/创建并进入/);
  await see("开始核对第一条公告");
  await shot("new");
  await click("处置统计");
  await see("0 / 0");
  assert.equal(
    await page.locator("dialog .outcomes strong").first().innerText(),
    "—",
  );
  await page.keyboard.press("Escape");
  await click(/导入公告/);
  await click(/粘贴文本/);
  const input = JSON.parse(
    readFileSync(resolve(root, "examples/offline.json"), "utf8"),
  );
  input.events[1].text +=
    '<img src="https://tracking.invalid/test" onerror="window.scriptRan=true">';
  await page.locator("textarea").fill(JSON.stringify(input));
  await page.getByLabel("允许将公开原文用于模型分析").check();
  await click("预览导入");
  await see("确认导入");
  await shot("preview");
  await click("确认保存");
  await see("最近判断");
  await click("处置统计");
  await see("6 小时 10 分");
  assert.deepEqual(await page.locator(".outcomes strong").allInnerTexts(), [
    "0%",
    "100%",
    "0 / 2",
    "6 小时 10 分",
  ]);
  await page.getByLabel("统计时间窗").selectOption("7");
  await see("1 / 7");
  await shot("outcomes");
  await page.setViewportSize({ width: 390, height: 820 });
  await shot("outcomes-compact");
  assert(
    await page
      .locator("dialog")
      .evaluate((d) => d.scrollWidth <= d.clientWidth),
  );
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 1440, height: 920 });
  await click("提醒记录");
  await see("未读 · 1");
  await shot("inbox");
  await page.locator(".inbox button").first().click();
  await see("仅 macOS 需要升级到 4.8.4");
  await click("提醒记录");
  await see("未读 · 0");
  assert.equal(await button("本页标为已读").count(), 0);
  await page.keyboard.press("Escape");
  await click("返回最新");
  await see("已验证修复");
  await click("提醒记录");
  await see("未读 · 0");
  assert(await button("本页标为已读").isDisabled());
  await page.keyboard.press("Escape");
  await page
    .locator("nav")
    .getByRole("button", { name: /情报流/ })
    .click();
  // An answer is drawn in the turn that delivers it. Left to a later task, the
  // browser could paint a loading state first.
  const drawn = page.evaluate(
    () =>
      new Promise((done) => {
        const bridge = window.__TAURI_INTERNALS__;
        const { invoke } = bridge;
        bridge.invoke = (name, args) => {
          const answer = invoke(name, args);
          if (args.input.op === "detail") {
            bridge.invoke = invoke;
            answer.then(async () => {
              for (let i = 0; i < 100; i++) await null;
              done(document.querySelector(".detail h1")?.textContent);
            });
          }
          return answer;
        };
      }),
  );
  await page.locator(".event-row").first().click();
  assert.equal(await drawn, "已验证修复");
  await see("已验证修复");
  await page.locator(".detail-section button.list-row").last().click();
  await page
    .getByText(/<img src=/)
    .first()
    .waitFor();
  assert(!(await page.evaluate(() => window.scriptRan)));
  await page.keyboard.press("Escape");
  await page.getByPlaceholder(/只保存在本地/).fill("仅限本机");
  await click("保存笔记");
  await see("仅限本机");
  await page
    .locator("nav")
    .getByRole("button", { name: /数据源/ })
    .click();
  await see("CISA KEV");
  await shot("sources");
  await click(/安全简报/);
  await page.getByLabel(/截至时刻/).fill("2026-12-29T08:00:00+11:00");
  await click("生成简报");
  await see("[adv-v1]");
  await shot("daily");
  await click("导出公开版");
  await page.locator(".public-copy").waitFor();
  for (const kind of ["PDF", "DOCX", "Markdown"]) {
    await page
      .locator("dialog")
      .getByRole("button", { name: kind, exact: true })
      .click();
    await click("保存到文件");
    await page
      .locator(".artifact-list small")
      .filter({ hasText: (kind === "Markdown" ? "MD" : kind) + " · 保存成功" })
      .waitFor();
  }
  await shot("public-copy");
  await click("保存到文件");
  await see("该文件已存在");
  await see("重试导出");
  await page.keyboard.press("Escape");
  await page.locator(".report .link").first().click();
  await see("当前版本满足公告要求");
  assert(!(await page.locator(".detail").innerText()).includes("4.8.4"));
  await click("返回最新");
  await see("已验证修复");
  await click(/设置与诊断/);
  await page.getByLabel(/处理策略/).selectOption("local");
  await page.getByLabel("本机模型").fill("test-offline");
  await click("保存模型设置");
  await see("已保存模型策略");
  await page
    .locator("nav")
    .getByRole("button", { name: /情报流/ })
    .click();
  await page.locator(".event-row").first().click();
  await click("预览发送字段");
  const evidence = await page.locator("dialog pre").innerText();
  assert(
    evidence.includes("adv-v2") &&
      !evidence.includes("仅限本机") &&
      !evidence.includes("inv-2"),
  );
  await shot("analysis");
  await page.keyboard.press("Escape");
  await click("对比时点");
  await see("处置变化");
  await shot("frames");
  await page.getByLabel("目标简报").selectOption({ index: 1 });
  await click("加入简报");
  await see("附录 · 时点对比");
  await shot("appendix");
  await click(/设置与诊断/);
  await page.getByLabel(/界面语言/).selectOption("en");
  await page.getByLabel(/外观/).selectOption("dark");
  await page.getByLabel("工作区时区").fill("UTC");
  await click("保存偏好");
  await see("Save preferences");
  await click(/Intelligence/);
  await page.locator(".event-row").first().click();
  await see("Fix verified");
  const listDate = page.locator(".event-row time").first();
  const utcDisplay = await listDate.innerText();
  assert.match(utcDisplay, /[A-Z][a-z]{2}/);
  await page.locator("nav").getByRole("button", { name: "Settings" }).click();
  await page.getByLabel("Time zone").fill("Asia/Shanghai");
  await click("Save preferences");
  await see("Settings saved");
  await click(/Intelligence/);
  await page.locator(".event-row").first().click();
  await see("Fix verified");
  assert.notEqual(await listDate.innerText(), utcDisplay);
  await shot("english-dark");
  async function paste(format, text) {
    await click("Import data");
    await page.getByLabel(/^Format/).selectOption(format);
    await click("Paste text");
    await page.locator("dialog textarea").fill(text);
    await click("Preview import");
    await page.getByRole("dialog", { name: "Confirm import" }).waitFor();
    await page.locator("dialog button.primary").last().click();
    await page.getByRole("dialog").waitFor({ state: "detached" });
  }
  await click("Import data");
  await page.getByLabel(/^Format/).selectOption("device_csv");
  await click("Preview import");
  await page.getByRole("dialog", { name: "Confirm import" }).waitFor();
  await see("10000");
  await click("Save import");
  await page.locator("dialog progress").waitFor();
  await shot("bulk");
  await click("Cancel import");
  await see(/Import cancelled/);
  await page.keyboard.press("Escape");
  await click("Inventory");
  await see("Latest observation");
  await page.locator("main tbody tr").first().waitFor();
  assert.equal(await page.getByText("Willow", { exact: true }).count(), 0);
  await click(/Intelligence/);
  await paste(
    "vendor",
    JSON.stringify({
      id: "IC-207",
      product: "Ink",
      title: "Ink Linux advisory",
      text: "Update to 1.3.0",
      signals: { kev: true },
      rules: [{ platform: "linux", introduced: "1.2.0", fixed: "1.3.0" }],
    }),
  );
  const csv = "asset,product,platform,version,collected_at,coverage\n";
  await paste(
    "device_csv",
    csv + "LIN-01,Ink,linux,1.2.10,2026-12-27T10:30:00Z,complete",
  );
  await click("Inventory");
  await see("Latest observation");
  await click("Ink");
  await page.locator("dialog").getByText("LIN-01").waitFor();
  await shot("asset");
  await page.keyboard.press("Escape");
  await page.locator("nav").getByRole("button", { name: /Tasks/ }).click();
  await click("LIN-01");
  await see("Listed in KEV");
  await page.getByLabel(/^Owner/).fill("team-a");
  await page.getByLabel("Reason and plan").fill("Test update on Linux");
  await click("Save decision");
  await page.locator("dialog tbody").getByText("In progress").waitFor();
  await page
    .locator("dialog")
    .getByLabel(/^Action/)
    .selectOption("submit");
  await page.getByLabel("Reason and plan").fill("Verify with inventory");
  await click("Save decision");
  await page
    .locator("dialog tbody")
    .getByText("Pending verification")
    .waitFor();
  await shot("pending");
  await page.keyboard.press("Escape");
  await paste(
    "device_csv",
    csv + "LIN-01,Ink,linux,1.3.0,2026-12-28T10:30:00Z,complete",
  );
  await page
    .locator("tr")
    .filter({ hasText: "LIN-01" })
    .getByText("Verified")
    .waitFor();
  await shot("tasks");
  const timestamp = "2026-12-28T11:00:00+11:00";
  const samples = [
    {
      kind: "advisory",
      source: "Author",
      evidence_id: "root",
      observed_at: timestamp,
      text: "Example release notes.",
    },
    ...Array.from({ length: 184 }, (_, i) => ({
      kind: "reprint",
      source: "Publisher " + (i + 1),
      evidence_id: "sample-" + i,
      observed_at: timestamp,
      cites: "root",
      text: "Independent copy with a citation.",
    })),
  ];
  await paste(
    "stream",
    JSON.stringify({
      advisory_id: "IC-GRAPH",
      product: "Maple",
      events: samples,
    }),
  );
  await click("Evidence graph");
  const finish = await record(page, resolve(out, "graph-budget.mp4"));
  const step = async () => {
    if (process.env.ARGUS_RECORD) await page.waitForTimeout(850);
  };
  await step();
  await click(/IC-GRAPH/);
  await see("Display budget reached");
  await step();
  await shot("budget");
  assert.equal(await page.locator(".graph-node").count(), 119);
  await click("Continue");
  await see("Final page");
  await step();
  await click("Previous");
  await see("Display budget reached");
  await page.getByLabel("Compact", { exact: true }).check();
  await page.locator(".graph-node").nth(2).waitFor({ state: "detached" });
  await step();
  await shot("compact");
  await click("Table");
  await step();
  await page
    .locator(".graph-pane tbody")
    .getByRole("button", { name: "Supports" })
    .click();
  await see("Example release notes.");
  await step();
  await finish();
  await page.keyboard.press("Escape");
  const shared = {
    id: "ZX-72",
    title: "Ink compatibility",
    product: "Ink",
    aliases: ["CVE-2099-7123"],
    published_at: "2026-12-24T19:00:00Z",
  };
  await paste(
    "vendor",
    JSON.stringify([
      {
        ...shared,
        publisher: "Alpha",
        text: "Linux fix 1.4.0",
        rules: [{ platform: "linux", fixed: "1.4.0" }],
      },
      {
        ...shared,
        publisher: "Beta",
        author: "Beta lab",
        independent: true,
        text: "Linux fix 1.3.0",
        rules: [{ platform: "linux", fixed: "1.3.0" }],
      },
    ]),
  );
  await page
    .locator("nav")
    .getByRole("button", { name: /Intelligence/ })
    .click();
  await page.locator(".event-row").filter({ hasText: "CVE-2099-7123" }).click();
  await click("Cross-check sources");
  await see("2 active independent sources");
  assert.equal(await page.locator(".review-grid .original").count(), 2);
  await shot("dispute");
  await click("Review by asset");
  await click("LIN-01");
  await page
    .locator("dialog")
    .getByLabel(/^Action/)
    .selectOption("review");
  await page.getByLabel(/^Evidence to use/).selectOption({ index: 1 });
  await page.getByLabel(/Deadline with offset/).fill("2099-12-30T03:00:00Z");
  await page
    .getByLabel("Reason and plan")
    .fill("Checked the applicable Linux advisory");
  await click("Save decision");
  await page
    .locator("dialog")
    .getByText("Checked the applicable Linux advisory")
    .waitFor();
  await shot("manual");
  await page.keyboard.press("Escape");
  await page
    .locator("nav")
    .getByRole("button", { name: /Settings/ })
    .click();
  await page.getByLabel("CVSS for P1").fill("8.4");
  await click("Save and recalculate");
  await see("recalculated");
  await shot("policy");
  await click("Use defaults");
  await click("Save and recalculate");
  await see("argus-1-p2");
  await page.locator("nav").getByRole("button", { name: "Research" }).click();
  await click("Import PDF");
  await page
    .getByLabel("Original title")
    .fill("Time Windows for Cloud Change Reviews");
  await page.getByRole("textbox", { name: "arXiv ID" }).fill("2612.99999v2");
  await page.getByLabel("I may retain").check();
  await page.getByLabel("Allow redistribution").check();
  await click("Preview import");
  await see("Two columns");
  await shot("paper-preview");
  await click("Save import");
  await page.locator(".library .list-row").first().click();
  await see("Can a fixed review window");
  await shot("paper");
  for (const [field, printed, text] of [
    ["question", 101, "fixed review window"],
    ["dataset", 101, "Cedar Ledger"],
    ["conclusion", 102, "duplicate notices"],
    ["limitations", 102, "simulated projects"],
  ]) {
    await page.locator('[data-cite="' + field + '"]').click();
    await page
      .getByRole("dialog", { name: new RegExp("Printed page " + printed) })
      .waitFor();
    assert((await page.locator("dialog mark").innerText()).includes(text));
    if (field === "dataset") await shot("paper-citation");
    await page.keyboard.press("Escape");
  }
  await page.locator(".research-paper button[aria-pressed]").click();
  await see("Unsave");
  await page
    .getByPlaceholder("Saved locally and linked")
    .fill("Keep this in the private notebook.");
  await click("Add note");
  await page
    .locator(".analysis")
    .getByText("Keep this in the private notebook.")
    .waitFor();
  await page.setViewportSize({ width: 390, height: 834 });
  await page.locator(".research-paper h1").scrollIntoViewIfNeeded();
  assert(
    await page
      .locator(".research-paper")
      .evaluate((node) => node.scrollWidth <= node.clientWidth + 1),
  );
  assert(
    await page
      .locator(".study-title")
      .evaluate(
        (node) =>
          node.querySelector("h1").clientWidth >= node.clientWidth - 2 &&
          node.querySelector("p").getBoundingClientRect().top >=
            node.querySelector("h1").getBoundingClientRect().bottom,
      ),
  );
  await shot("paper-mobile");
  await page.setViewportSize({ width: 1440, height: 920 });
  await click("Archive to Aether");
  await click("Choose folder");
  await see("Reading Room");
  assert.equal(await page.locator("dialog").count(), 1);
  await click("Save card");
  await see("Delivery manifest");
  await shot("aether");
  await click("Save card");
  await see("Already archived");
  await click("Revoke access");
  await see("No folder authorized");
  await click("Save card");
  await see("Authorize a folder first");
  await page.keyboard.press("Escape");
  await click("Library");
  await click(/^Saved$/);
  await see("Time Windows for Cloud");
  await page.locator("nav").getByRole("button", { name: "Exchange" }).click();
  await click("Import advisory");
  await click("Paste text");
  await page
    .locator("dialog textarea")
    .fill(readFileSync(resolve(root, "examples/exchange.json"), "utf-8"));
  await page.getByLabel("Allow redistribution").check();
  await click("Preview import");
  await click("Save import");
  await page.getByRole("dialog").waitFor({ state: "detached" });
  await see("Cedar training record A");
  await page.getByLabel("Filter advisories").fill("CEDAR-");
  assert.equal(
    await page.getByLabel("Filter advisories").inputValue(),
    "CEDAR-",
  );
  await page.locator(".transfer-list .check").first().waitFor();
  await page.waitForFunction(
    () => document.querySelectorAll(".transfer-list .check").length === 5,
  );
  await click("Select page");
  await click("Preview fields");
  await see("cedar-example.txt");
  await see("Included 2 · Skipped 3");
  await page.locator(".toast button").click();
  await page.getByLabel("I verified the fields").check();
  await shot("trace");
  await click("Choose folder and export");
  await see("indicators.json");
  await see("summary.txt");
  await see("manifest.json");
  const passphrase = crypto.randomUUID();
  await page.locator("nav").getByRole("button", { name: "Settings" }).click();
  await click("Export diagnostics");
  await see("Redacted diagnostics saved");
  await page.locator(".file-receipt").waitFor();
  await click("Create encrypted backup");
  await page.getByLabel("New passphrase").fill(passphrase);
  await page.getByLabel("Repeat passphrase").fill("incorrect");
  assert(await button("Choose backup location").isDisabled());
  await page.getByLabel("Repeat passphrase").fill(passphrase);
  await click("Choose backup location");
  await page.getByText("Encrypted backup saved").waitFor({ timeout: 30000 });
  await page.locator(".health-grid").scrollIntoViewIfNeeded();
  await shot("local-data");
  await page.locator("header .workspace").click();
  await click("English");
  await click("Restore from backup");
  await page.getByLabel("New workspace name").fill("Recovery test");
  await page.getByLabel("Backup passphrase").fill(passphrase);
  await click("Choose backup and restore");
  await page
    .locator("header .workspace")
    .filter({ hasText: "Recovery test" })
    .waitFor({ timeout: 30000 });
  await page.locator("nav").getByRole("button", { name: "Research" }).click();
  await page.locator(".library .list-row").first().click();
  await see("Keep this in the private notebook.");
  await see("Can a fixed review window");
  await page.locator("nav").getByRole("button", { name: "Settings" }).click();
  assert(!(await page.getByLabel("Network access for configured").isChecked()));
  await click("Delete workspace");
  await page.getByLabel("Type the workspace name").fill("Incorrect workspace");
  assert(await button("Permanently delete").isDisabled());
  await page.getByLabel("Type the workspace name").fill("Recovery test");
  await click("Permanently delete");
  await see("测试工作区");
  assert.equal(await button("Recovery test").count(), 0);
  assert.deepEqual(errors, []);
  assert.deepEqual(external, []);
  console.log(
    "PASS offline UI / timeline / archive paging / outcome metrics / inbox read & replay / import / cancel 10000 rows / notes / locale / mobile / verification / graph / pagination / appendix / review / research / archive / exchange / diagnostic counters / encrypted backup & restore / scoped deletion. Unrequested network calls: 0",
  );
} catch (error) {
  console.error(errors, external);
  console.error((await page.locator("body").innerText()).slice(0, 1300));
  await shot("failure");
  throw error;
} finally {
  proc.stdin.end();
  await browser.close();
}
