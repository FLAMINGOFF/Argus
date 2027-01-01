// Optional. Use only with a separately provisioned offline loopback server.
// No response fixture, provider key, cloud slot or user's workspace is used.
import { harness } from "./harness.mjs";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { once } from "node:events";
import { readFileSync } from "node:fs";

const [provider, port, model] = process.argv.slice(2);
assert(["mlx", "omlx", "ollama"].includes(provider));
assert(/^\d{4,5}$/.test(port) && Number(port) >= 1024 && Number(port) <= 65535);
assert(model && model.length <= 256);
const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
const report = (row) =>
  console.log(JSON.stringify({ checked_at: new Date().toISOString(), ...row }));
const sha = (value) =>
  createHash("sha256").update(JSON.stringify(value)).digest("hex");
const app = git("rev-parse", "HEAD");
report({
  event: "start",
  app,
  tracked_changes: !!git("status", "--porcelain", "--untracked-files=no"),
  provider,
  model_sha256: sha(model),
});

async function exercise(sample, authorized) {
  const { proc, click, see, browser, page, errors, external } = await harness();
  const demo = sample === "SC-042";
  const panel = page.locator(".detail-section").filter({ hasText: "辅助分析" });
  const nav = (name) =>
    page.locator("nav").getByRole("button", { name }).click();
  try {
    await page.goto("https://argus.localhost/");
    await page.evaluate(() => {
      const invoke = window.argusTestRequest;
      window.localRuns = [];
      window.argusTestRequest = async (input) => {
        const response = await invoke(input);
        if (input.op === "analyze")
          window.localRuns.push({
            result: response.Ok,
            error: response.Err?.code,
            slot: input.args.slot,
          });
        return response;
      };
    });
    if (demo) {
      await click(/体验演示/);
      await see("仅 macOS 需要升级到 4.8.4");
    } else {
      await click(/创建本地工作区/);
      await page.locator("form input").fill("离线练习");
      await click(/创建并进入/);
      await see("开始核对第一条公告");
      for (const [format, file] of [
        ["vendor", "01-advisory.json"],
        ["device_csv", "02-inventory.csv"],
      ]) {
        await page
          .locator("aside")
          .getByRole("button", { name: "导入资料" })
          .click();
        await page.getByLabel(/^资料格式/).selectOption(format);
        await click("粘贴文本");
        await page
          .locator("dialog textarea")
          .fill(readFileSync("../../examples/quickstart/" + file, "utf8"));
        if (format === "vendor") {
          const consent = page.getByLabel("允许将公开原文用于模型分析");
          assert(!(await consent.isChecked()));
          if (authorized) await consent.check();
        }
        await click("预览导入");
        await page.getByRole("dialog", { name: "确认导入" }).waitFor();
        await click("确认保存");
        await page.getByRole("dialog").waitFor({ state: "detached" });
      }
    }
    await nav(/设置与诊断/);
    await page.getByLabel(/处理策略/).selectOption("local");
    await page.getByLabel("本机服务").selectOption(provider);
    await page.getByLabel("回环地址").fill("http://127.0.0.1:" + port);
    await page.getByLabel("本机模型").fill(model);
    await page.getByLabel(/第二模型/).fill("");
    await click("保存模型设置");
    await see("已保存模型策略");
    await click("测试已保存的本机连接");
    await page.waitForFunction(
      (name) =>
        Array.from(document.querySelectorAll("#models option")).some(
          (o) => o.value === name,
        ),
      model,
      { timeout: 80000 },
    );
    await nav(/情报流/);
    await page.locator(".event-row").first().click();
    await panel.getByText(/预览发送字段/).waitFor();
    assert.equal(await page.locator(".event-head code").innerText(), sample);
    const tasks = page.locator(".detail tbody").first();
    const expected = await tasks.innerText();
    const runs = () => page.evaluate(() => window.localRuns);
    if (!authorized) {
      await click("预览发送字段");
      await see("没有获准分析的证据，请先查看来源授权");
      assert.deepEqual(await runs(), []);
      assert.equal(await page.locator("dialog").count(), 0);
      report({
        event: "no_consent",
        sample,
        blocked: true,
        analyze_commands: 0,
      });
      return;
    }
    let accepted = 0,
      calls = 0;
    async function send(purpose, previous) {
      const cached = !!previous;
      await click("预览发送字段");
      const dialog = page.locator("dialog");
      const view = JSON.parse(await dialog.locator("pre").innerText());
      const preview = await dialog.innerText();
      assert.equal(preview.includes("已有缓存"), cached);
      assert.equal(preview.includes("仅发送到已配置的本机服务"), !cached);
      assert.equal(view.advisory_id, sample);
      assert.equal(view.purpose, purpose);
      assert.equal(view.evidence.length, demo ? 2 : 1);
      const ids = view.evidence.map((e) => e.evidence_id);
      if (demo) assert.deepEqual(ids, ["adv-v1", "adv-v2"]);
      else assert.equal(view.evidence[0].product, "Lumen Memo");
      assert(
        !/lab-red|lab-green|lab-blue|inv-1|inv-2|MAC-01|WIN-01|PRIVATE|设备笔记/.test(
          JSON.stringify(view),
        ),
      );
      const start = performance.now();
      await click("确认分析");
      await dialog.waitFor({ state: "hidden", timeout: 85000 });
      const results = await runs();
      const elapsed_ms = +(performance.now() - start).toFixed(2);
      assert.equal(results.length, ++calls);
      const { result, error, slot } = results.at(-1);
      assert.equal(slot, "local");
      assert.equal(error, undefined);
      assert.equal(result.cached, cached);
      assert.equal(result.model, model);
      assert.equal(await tasks.innerText(), expected);
      const status = result.status;
      const record = {
        event: "analysis",
        sample,
        purpose,
        status,
        cached,
        elapsed_ms,
        evidence: ids,
        preview_sha256: sha(view),
        task_unchanged: true,
      };
      if (status === "accepted") {
        const brief = result.brief;
        assert.equal(brief.advisory_id, sample);
        assert(brief.claims.length);
        const refs = brief.claims.flatMap((c) => c.evidence_refs);
        assert(refs.length > 0 && refs.every((id) => ids.includes(id)));
        record.claims = brief.claims.length;
        record.refs = refs;
        record.answer_sha256 = sha(brief);
        if (cached) assert.equal(record.answer_sha256, previous);
        const output = panel.locator(".analysis").first();
        await output.getByText(brief.claims[0].text).first().waitFor();
        await output
          .getByText("[" + refs[0] + "]", { exact: true })
          .first()
          .click();
        const source = page.locator("dialog");
        await source.getByText(refs[0], { exact: true }).waitFor();
        assert.equal(
          await source.locator("mark").innerText(),
          view.evidence.find((e) => e.evidence_id === refs[0]).text,
        );
        await page.keyboard.press("Escape");
        record.opened = refs[0];
        if (!cached) accepted++;
      } else {
        assert(!cached);
        assert(!result.brief);
        await panel.locator('[role="alert"]').waitFor();
      }
      report(record);
      return record.answer_sha256;
    }
    for (const purpose of ["classify", "translate", "brief", "question"]) {
      await panel.locator("select").nth(1).selectOption(purpose);
      if (purpose === "question")
        await panel.locator("textarea").fill("本机版本有依据吗？");
      const digest = await send(purpose);
      if (digest) await send(purpose, digest);
    }
    assert.equal(calls, 4 + accepted);
    report({
      event: "summary",
      sample,
      requested: 4,
      accepted,
      rejected: 4 - accepted,
      cache_checks: calls - 4,
      browser_external: external.length,
    });
  } finally {
    const ended = once(proc, "exit");
    proc.stdin.end();
    await browser.close();
    assert.deepEqual(await ended, [0, null]);
    assert.deepEqual(errors, []);
    assert.deepEqual(external, []);
  }
}
await exercise("LumenLab/LM-017", false);
await exercise("LumenLab/LM-017", true);
await exercise("SC-042", true);
report({ event: "end", app });
