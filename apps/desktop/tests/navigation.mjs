// Exercise real keyboard activation and responses over the desktop IPC bridge.
import { strict as assert } from "node:assert";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { harness } from "./harness.mjs";

const { root, proc, browser, page, click, see, errors, external, shot } =
  await harness();
const el = (selector) => page.locator(selector);
const press = (key) => page.keyboard.press(key);
const nav = (name) => el("nav").getByRole("button", { name }).click();
const sample = (name) =>
  JSON.parse(readFileSync(resolve(root, "examples", name), "utf8"));
const rows = el(".event-row");
const input = el("dialog input");
const matches = el("dialog .list-row");
const detail = el(".event-head code");
const first = "LumenLab/DOC-1001",
  second = "LumenLab/DOC-1002";

async function paste(format, records) {
  await el("aside").getByRole("button", { name: "导入资料" }).click();
  await page.getByLabel(/^资料格式/).selectOption(format);
  await click("粘贴文本");
  await el("dialog textarea").fill(JSON.stringify(records));
  await click("预览导入");
  await page.getByRole("dialog", { name: "确认导入" }).waitFor();
  await click("确认保存");
  await el("dialog").waitFor({ state: "detached" });
  await nav(/情报流/);
}
async function search(origin) {
  await nav(/今日概览/);
  if (origin === "row") {
    await nav(/情报流/);
    await rows.filter({ hasText: first }).click();
    await detail.filter({ hasText: first }).waitFor();
  }
  if (origin === "button") await el(".global-search").click();
  else await press("Control+k");
  await el("dialog input:focus").waitFor();
  await matches.nth(11).waitFor();
}
async function target() {
  await el("dialog .list-row:only-child.active small")
    .filter({ hasText: second })
    .waitFor();
}
async function opened(id) {
  await el("dialog").waitFor({ state: "detached" });
  await detail.filter({ hasText: id }).waitFor();
  await see("模型未启用");
  assert.equal(await detail.textContent(), id);
}

try {
  await page.goto("https://argus.localhost/");
  await click(/体验演示/);
  await see("仅 macOS 需要升级到 4.8.4");
  await page.setViewportSize({ width: 390, height: 560 });
  await click("导航");
  await el("aside.reveal").waitFor();
  await press("Escape");
  await el(".hamburger:focus").waitFor();
  assert.equal(await el("aside.reveal").count(), 0);
  assert(await el(".history-banner").isVisible());
  await page.setViewportSize({ width: 1280, height: 810 });
  await click("返回最新");
  await see("已验证修复");
  const note = page.getByPlaceholder(/只保存在本地/);
  await note.fill("尚未保存的复核依据");
  await press("Escape");
  assert(await note.isVisible());
  await page.getByRole("button", { name: "保存笔记" }).focus();
  await press("Escape");
  await el("textarea:focus").waitFor();
  assert.equal(await note.inputValue(), "尚未保存的复核依据");
  await note.fill("");
  await click(/切换工作区/);
  await click(/创建本地工作区/);
  await el("form input").fill("公告核对");
  await click("创建并进入");
  await see("开始核对第一条公告");

  // Trace requests without changing the transport. Hold one response on
  // demand so stale result handling can be tested without a timing race.
  await page.evaluate(() => {
    const call = window.argusTestRequest;
    window.opened = [];
    window.argusTestRequest = async (request) => {
      if (["models", "analyses", "detail"].includes(request.op))
        window.opened.push([request.op, request.id]);
      const reply = await call(request);
      if (request.op === "detail" && request.id === window.deferDetail) {
        window.deferDetail = null;
        await new Promise((done) => (window.resumeDetail = done));
      }
      if (
        request.op === "events" &&
        request.query.q === window.hold &&
        window.hold
      ) {
        window.hold = null;
        await new Promise((done) => (window.release = done));
      }
      return reply;
    };
  });
  const base = sample("quickstart/01-advisory.json");
  await paste(
    "vendor",
    Array.from({ length: 14 }, (_, i) => ({
      ...base,
      id: "DOC-" + (1001 + i),
      title: "同名桌面客户端更新公告",
      product: "Lumen Document Collaboration Desktop for macOS",
      url: "https://example.invalid/advisory/" + i,
      signals: { kev: true, cvss: 9.8 },
    })),
  );
  await rows.nth(13).waitFor();
  await rows.first().click();
  await opened(first);
  await page.evaluate(() => document.fonts.ready);
  assert(
    await el(".event-row .ref").evaluateAll(
      (nodes) =>
        nodes.length === 14 &&
        nodes.every(
          (node) =>
            node.clientWidth > 0 && node.scrollWidth <= node.clientWidth + 1,
        ),
    ),
  );
  assert.deepEqual(await page.evaluate(() => window.opened), [
    ["detail", first],
  ]);
  await press("Control+k");
  await el("dialog input:focus").waitFor();
  await press("Escape");
  await el(".event-row:focus").waitFor();

  for (const origin of ["row", "button", "nav"]) {
    await search(origin);
    await page.evaluate(() => {
      window.opened = [];
    });
    await page.keyboard.insertText("DOC-1002");
    await target();
    await press("Enter");
    await opened(second);
    // A second activation of the opener can otherwise replace the detail.
    assert.deepEqual(await page.evaluate(() => window.opened), [
      ["detail", second],
    ]);
  }

  // A slower earlier click must not replace the new detail or its draft.
  // Filtering while it is open must not fetch either detail again.
  await rows.filter({ hasText: first }).waitFor();
  await page.evaluate((id) => {
    window.opened = [];
    window.deferDetail = id;
  }, first);
  await rows.filter({ hasText: first }).click();
  await page.waitForFunction(() => !!window.resumeDetail);
  assert.equal(await detail.count(), 0);
  await rows.filter({ hasText: second }).click();
  await opened(second);
  await note.fill("复核第二条公告");
  await page.evaluate(() => window.resumeDetail());
  const filter = el(".stream .searchbox input");
  await filter.fill("DOC-1001");
  await el(".event-row:only-child").filter({ hasText: first }).waitFor();
  await filter.fill("");
  await rows.nth(13).waitFor();
  assert.equal(await detail.textContent(), second);
  assert.equal(await note.inputValue(), "复核第二条公告");
  await note.fill("");
  assert.deepEqual(await page.evaluate(() => window.opened), [
    ["detail", first],
    ["detail", second],
  ]);

  await search("nav");
  await input.dispatchEvent("keydown", { key: "Enter", isComposing: true });
  await input.dispatchEvent("keydown", { key: "Enter", keyCode: 229 });
  assert(await input.isVisible());
  await press("Tab");
  await press("ArrowDown");
  assert.equal(await el("dialog .active:focus small").textContent(), second);
  await press("Enter");
  await opened(second);

  await search("button");
  await page.setViewportSize({ width: 390, height: 560 });
  for (let i = 0; i < 11; i++) await press("ArrowDown");
  await page.waitForFunction(() => {
    const last = document.querySelector("dialog .list-row:last-child.active");
    if (!last) return false;
    const rect = last.getBoundingClientRect(),
      bounds = last.closest("dialog").getBoundingClientRect();
    return rect.top >= bounds.top && rect.bottom <= bounds.bottom + 1;
  });
  for (let i = 0; i < 11; i++) await press("ArrowUp");
  await page.waitForFunction(() => {
    const row = document.querySelector("dialog .list-row:first-child.active");
    const header = document.querySelector("dialog .modal-head");
    return (
      row &&
      row.getBoundingClientRect().top >= header.getBoundingClientRect().bottom
    );
  });
  assert.equal(
    await input.getAttribute("aria-activedescendant"),
    await el('dialog [aria-selected="true"]').getAttribute("id"),
  );
  await press("Escape");
  await page.setViewportSize({ width: 1280, height: 810 });

  for (const quick of [true, false]) {
    if (quick) await search("nav");
    else await nav(/情报流/);
    const field = quick ? input : el(".stream .searchbox input");
    const options = quick ? matches : rows;
    await options.nth(1).waitFor();
    await page.evaluate(() => {
      window.hold = "DOC-1002";
      window.release = null;
    });
    await field.fill("DOC-1002");
    await page.waitForFunction(() => !!window.release);
    assert.equal(await options.count(), 0);
    await press("Enter");
    assert(await field.isVisible());
    assert.equal(await detail.count(), 0);
    // Complete a newer query first. Late responses must not replace it.
    await field.fill("DOC-1001");
    await options.filter({ hasText: first }).waitFor();
    await page.evaluate(() => window.release());
    await options.first().click();
    await opened(first);
  }

  const data = sample("offline.json");
  for (const event of data.events.slice(0, 5))
    for (const key of ["published_at", "observed_at"])
      if (event[key]) event[key] = event[key].replace("2026", "2025");
  Object.assign(data.events[5], {
    observed_at: "2026-12-28T09:00:00+11:00",
    published_at: "2026-12-28T08:55:00+11:00",
  });
  await nav(/今日概览/);
  await paste("stream", data);
  await rows.filter({ hasText: "SC-042" }).click();
  await click("展开图谱");
  await el(".diagram").waitFor();
  await click("表格");
  for (const [id, year] of [
    ["adv-v1", "2025"],
    ["adv-v2", "2026"],
  ]) {
    const stamp = el(".graph-pane tbody tr")
      .filter({ hasText: "vendor" })
      .filter({ hasText: id })
      .first()
      .locator("time");
    assert.match(await stamp.innerText(), new RegExp(year + ".*GMT\\+11"));
    assert((await stamp.getAttribute("datetime")).startsWith(year));
  }
  assert.deepEqual(errors, []);
  assert.deepEqual(external, []);
  console.log(
    "PASS navigation, keyboard selection, IME, delayed queries, drawer, draft, advisory IDs, history boundaries and detail requests.",
  );
} catch (error) {
  await shot("navigation-failure");
  throw error;
} finally {
  proc.stdin.end();
  await browser.close();
}
