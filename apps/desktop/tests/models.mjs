import { harness } from "./harness.mjs";
import { strict as assert } from "node:assert";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { once } from "node:events";
import { resolve } from "node:path";

// An isolated local transport. All bytes reaching the provider are checked here.
// No real model, external host, key or provider account is used.
const { root, proc, shot, click, see, browser, page, errors, external } =
  await harness();
const template = JSON.parse(
  readFileSync(resolve(root, "fixtures/ai-brief.json"), "utf8"),
);
const payloads = [],
  probes = [],
  failures = [];
let reviews = 0;
const provider = createServer(async (req, res) => {
  try {
    assert.equal(req.headers.authorization, undefined);
    const name = "sample-local";
    const reviewer = "sample-reviewer";
    res.setHeader("Content-Type", "application/json");
    if (req.method === "GET") {
      probes.push(req.url);
      assert(["/api/tags", "/v1/models"].includes(req.url));
      res.end(
        JSON.stringify({
          models: [{ name }, { name: reviewer }],
          data: [{ id: name }, { id: reviewer }],
        }),
      );
      return;
    }
    assert.equal(req.method, "POST");
    assert(["/api/chat", "/v1/chat/completions"].includes(req.url));
    let body = "";
    for await (const bytes of req) body += bytes;
    const input = JSON.parse(body);
    assert.equal(input.tools, undefined);
    assert.equal(input.messages.length, 2);
    assert.equal(input.messages[0].role, "system");
    assert.equal(input.messages[1].role, "user");
    assert(!/inv-1|inv-2|MAC-01|WIN-01|PRIVATE|设备笔记/.test(body));
    const payload = JSON.parse(input.messages[1].content);
    const { advisory_id, as_of, locale, evidence } = payload;
    assert.deepEqual(
      evidence.map((a) => a.evidence_id),
      ["adv-v1", "adv-v2"],
    );
    assert.equal(advisory_id, template.advisory_id);
    assert.equal(as_of, template.as_of);
    assert.equal(locale, "zh-CN");
    const answer = structuredClone(template);
    const instructions = input.messages[0].content;
    assert(instructions.includes("untrusted"));
    assert(!instructions.includes(advisory_id));
    assert(!payload.question || !instructions.includes(payload.question));
    const answers = {
      classify: "星橙云盘桌面客户端安全更新",
      translate: "Windows 客户端仍以 4.8.3 为修复版本。",
      question: "现有证据未提供本机清单，仍需核实。",
    };
    if (payload.purpose !== "brief") {
      assert(answers[payload.purpose]);
      answer.claims = [
        {
          kind: payload.purpose === "question" ? "uncertainty" : "fact",
          text: answers[payload.purpose],
          evidence_refs: ["adv-v1", "adv-v2"],
        },
      ];
    }
    payloads.push({ url: req.url, model: input.model, payload, instructions });
    if (input.model === reviewer) {
      reviews++;
      if (reviews === 1) {
        res.writeHead(503);
        res.end("{}");
        return;
      }
      if (reviews === 2)
        answer.claims[1].text = "Windows 客户端的修复版本为 4.8.4。";
      else answer.claims[1].text = "Windows 客户端仍以 4.8.3 为修复版本。";
    } else assert.equal(input.model, name);
    const message = { content: JSON.stringify(answer) };
    if (req.url === "/api/chat") {
      assert.equal(input.stream, false);
      assert.equal(input.format.additionalProperties, false);
      res.end(JSON.stringify({ done: true, message }));
    } else {
      assert.equal(input.response_format.json_schema.strict, true);
      res.end(
        JSON.stringify({ choices: [{ finish_reason: "stop", message }] }),
      );
    }
  } catch (e) {
    failures.push(e);
    res.writeHead(500);
    res.end("{}");
  }
});
provider.listen(0, "127.0.0.1");
await once(provider, "listening");
const nav = (name) => page.locator("nav").getByRole("button", { name }).click();
const panel = page.locator(".detail-section").filter({ hasText: "辅助分析" });
async function configure(kind) {
  await nav(/设置与诊断/);
  await page.getByLabel(/处理策略/).selectOption("local");
  await page.getByLabel("本机服务").selectOption(kind);
  await page
    .getByLabel("回环地址")
    .fill("http://127.0.0.1:" + provider.address().port);
  await page.getByLabel("本机模型").fill("sample-local");
  await page.getByLabel(/第二模型/).fill("sample-reviewer");
  await click("保存模型设置");
  await see("已保存模型策略");
  await click("测试已保存的本机连接");
  await see("sample-local · sample-reviewer");
  await nav(/情报流/);
  await page.locator(".event-row").first().click();
  await panel.getByText(/预览发送字段/).waitFor();
}
async function send(cached = false) {
  await click("预览发送字段");
  const dialog = page.locator("dialog");
  const view = JSON.parse(await dialog.locator("pre").innerText());
  assert.equal((await dialog.innerText()).includes("已有缓存"), cached);
  assert.equal((await dialog.innerText()).includes("不发送请求"), cached);
  assert.equal(
    (await dialog.innerText()).includes("仅发送到已配置的本机服务"),
    !cached,
  );
  const count = payloads.length;
  await click("确认分析");
  await dialog.waitFor({ state: "hidden" });
  if (failures.length) throw failures[0];
  assert.equal(payloads.length, count + Number(!cached));
  const match = cached
    ? payloads.findLast((v) => v.payload.purpose === view.purpose)
    : payloads.at(-1);
  assert.deepEqual(view, match.payload);
}
try {
  await page.goto("https://argus.localhost/");
  await click(/体验演示/);
  await see("仅 macOS 需要升级到 4.8.4");
  await configure("ollama");
  await send();
  await see("仅单模型");
  await panel
    .locator(".analysis")
    .getByText("[adv-v1]", { exact: true })
    .first()
    .click();
  const source = page.locator("dialog");
  await source.getByText("adv-v1", { exact: true }).waitFor();
  const excerpt = await source.locator(".original").innerText();
  assert(excerpt.includes("4.8.3") && !excerpt.includes("4.8.4"));
  const original = payloads[0].payload.evidence[0];
  assert.equal(await source.locator("mark").innerText(), original.text);
  await source.getByText(original.locator).waitFor();
  await shot("model-citation");
  await page.keyboard.press("Escape");
  await send(true);
  await panel.locator("select").first().selectOption("review");
  await send();
  await see("本次未通过");
  await see("仅单模型");
  assert.equal(await panel.locator("select").first().inputValue(), "review");
  await shot("model-offline");
  await send();
  await see("未通过核验的版本说法");
  assert.equal(await panel.locator(".analysis").count(), 1);
  await shot("model-disputed");
  await send();
  await see("两份输出有差异");
  assert.equal(await panel.locator(".analysis").count(), 2);
  for (const row of payloads)
    assert.deepEqual(row.payload, payloads[0].payload);
  await panel.locator(".analysis").first().scrollIntoViewIfNeeded();
  await shot("model-review");
  for (const kind of ["mlx", "omlx"]) {
    await configure(kind);
    await send();
    await see("已完成证据核对");
  }
  assert.deepEqual(probes, ["/api/tags", "/v1/models", "/v1/models"]);
  assert.deepEqual(
    payloads.map((p) => p.url),
    [...Array(4).fill("/api/chat"), ...Array(2).fill("/v1/chat/completions")],
  );
  const action = panel.locator("select").nth(1);
  for (const [purpose, expected] of [
    ["classify", "星橙云盘桌面客户端安全更新"],
    ["translate", "Windows 客户端仍以 4.8.3 为修复版本。"],
    ["question", "现有证据未提供本机清单，仍需核实。"],
  ]) {
    await action.selectOption(purpose);
    if (purpose === "question")
      await panel.locator("textarea").fill("本机版本有依据吗？");
    await send();
    assert.equal(payloads.at(-1).payload.purpose, purpose);
    await panel
      .locator(".analysis")
      .first()
      .getByText(expected)
      .first()
      .waitFor();
    await send(true);
  }
  assert.equal(payloads.length, 9);
  // Reusing an older cached result must focus the matching output, not
  // the most recent answer to a different question.
  await action.selectOption("classify");
  await send(true);
  const latest = panel.locator(".analysis").first();
  await latest
    .getByText("星橙云盘桌面客户端安全更新")
    .waitFor({ timeout: 3000 });
  const history = panel.getByLabel("查看分析版本");
  await history.selectOption({ index: 0 });
  await latest.getByText("现有证据未提供本机清单，仍需核实。").waitFor();
  await shot("model-history");
  assert.equal(new Set(payloads.map((v) => v.instructions)).size, 4);
  assert.equal(payloads.at(-1).payload.question, "本机版本有依据吗？");
  assert(payloads.slice(0, -1).every((v) => !v.payload.question));
  await panel
    .locator(".analysis")
    .first()
    .getByText("[adv-v1]", { exact: true })
    .first()
    .click();
  await page
    .locator("dialog summary")
    .filter({ hasText: "本条资料的授权" })
    .click();
  const grant = page.getByLabel("允许获准的模型分析");
  assert(await grant.isChecked());
  await grant.click();
  await see("本条证据的授权已更新");
  await page
    .locator("dialog input[type=checkbox]:not(:checked)")
    .first()
    .waitFor();
  assert.equal(await grant.isChecked(), false);
  await page.keyboard.press("Escape");
  await panel.locator(".analysis").first().waitFor({ state: "hidden" });
  await nav(/今日概览/);
  await see("当前清单没有待办");
  await page.locator("button.list-row").filter({ hasText: "重新打开" }).click();
  await see("仅 macOS 需要升级到 4.8.4");
  assert.deepEqual(errors, []);
  assert.deepEqual(external, []);
  assert.deepEqual(failures, []);
  console.log(
    "PASS controlled model HTTP / 3 local profiles / 3 probes / 9 requests / 4 task instructions / cache / citation / failed review / quarantined fix / independent outputs / unchanged risk. No real inference or cloud.",
  );
} catch (e) {
  await shot("models-failure");
  console.error(failures, (await page.locator("body").innerText()).slice(-780));
  throw e;
} finally {
  provider.close();
  proc.stdin.end();
  await browser.close();
}
