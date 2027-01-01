// Chromium plus a fresh release IPC process. Includes the browser and UI rendering.
import { harness } from "./harness.mjs";
import { resolve } from "node:path";
import { once } from "node:events";
import { strict as assert } from "node:assert";
const fixture = resolve(process.argv[2]);
const quick = process.argv.includes("--smoke");
const samples = quick ? 4 : 100;
let h;
function report(scenario, i, start, input = "", rows = 0, timings) {
  if (i < 0) return;
  console.log(
    JSON.stringify({
      scenario,
      browser: scenario === "cold" ? h.browser.version() : undefined,
      iteration: i + 1,
      elapsed_ms: +(performance.now() - start).toFixed(3),
      input,
      rows,
      timings,
    }),
  );
}
async function release() {
  if (!h) return;
  const { proc, browser, external, errors } = h;
  h = undefined;
  await browser.close();
  const result = once(proc, "exit");
  proc.stdin.end();
  assert.deepEqual(await result, [0, null]);
  assert.deepEqual(external, []);
  assert.deepEqual(errors, []);
}
const painted = (page) =>
  page.evaluate(
    () =>
      new Promise((done) =>
        requestAnimationFrame(() => requestAnimationFrame(() => done())),
      ),
  );
try {
  for (let i = 0; i < (quick ? 1 : 20); i++) {
    await release();
    const start = performance.now();
    h = await harness({ fixture });
    const { page, click } = h;
    await page.goto("https://argus.localhost/");
    await click(/离线性能测试/);
    await page.locator(".pane .list-row").first().click({ trial: true });
    await painted(page);
    report(
      "cold",
      i,
      start,
      "personal",
      await page.locator(".pane .list-row").count(),
    );
    assert.match(
      await page.locator(".status-line").first().innerText(),
      /20000.*20000/,
    );
  }
  const { page, click, shot } = h;
  await click("浏览情报流");
  await page.locator(".event-row").nth(49).waitFor();
  // Observe IPC completion as well as painted contents. The production promise and
  // response are unchanged. A previous matching list cannot satisfy the timing gate.
  await page.evaluate(() => {
    const request = window.argusTestRequest;
    // Trusted pointer-to-paint diagnostics run inside the original controller
    // interval. The pass/fail gate still includes all locator and driver work.
    document.addEventListener(
      "pointerdown",
      (event) => {
        const row = event.target.closest(".event-row");
        if (row && event.isTrusted)
          window.action = {
            id: row.querySelector(".ref").textContent,
            down: performance.now(),
          };
      },
      true,
    );
    window.argusTestRequest = async (input) => {
      const sent = performance.now();
      const response = await request(input);
      if (
        input.op === "detail" &&
        response.Ok &&
        window.action?.id === input.id
      ) {
        Object.assign(window.action, { sent, received: performance.now() });
      }
      if (input.op === "events" && response.Ok) {
        window.lastQuery = {
          text: input.query.q,
          first: response.Ok.items[0]?.id,
          rows: response.Ok.items.length,
        };
      }
      return response;
    };
  });
  const search = page.locator(".stream .searchbox input");
  async function query(text, rows) {
    await search.fill(text);
    await page.waitForFunction(
      ({ text, rows }) => {
        const result = window.lastQuery;
        return (
          result?.text === text &&
          result.rows === rows &&
          document.querySelectorAll(".event-row").length === rows &&
          document.querySelector(".event-row .ref")?.textContent ===
            result.first
        );
      },
      { text, rows },
    );
    await painted(page);
  }
  const id = (i) => "LAB-" + i.toString().padStart(5, "0");
  for (let i = -4; i < samples; i++) {
    const n = i + 4,
      index = (n * 7919 + 764203) % 97,
      tag = index.toString().padStart(2, "0");
    const text = [
      "维护",
      "通告组" + tag,
      "Release notes " + tag,
      id(1 + ((n * 59) % 19998)),
    ][n % 4];
    const rows = n % 4 === 3 ? 1 : 50;
    const start = performance.now();
    await query(text, rows);
    report("search", i, start, text, rows);
  }
  for (let i = -3; i < samples; i++) {
    const code = id(1 + (((i + 3) * 397 + 764203) % 3000));
    await query(code, 1);
    const start = performance.now();
    await page.locator(".event-row").click();
    const dispatched = performance.now() - start;
    await page.waitForFunction(
      (code) =>
        document.querySelector(".event-head code")?.textContent === code &&
        document.querySelector(".detail tbody tr") &&
        document
          .querySelector(".detail blockquote")
          ?.textContent.includes(code),
      code,
    );
    const timings = await page.evaluate(
      (code) =>
        new Promise((resolve, reject) =>
          requestAnimationFrame(() =>
            requestAnimationFrame(() => {
              const { id, down, sent, received } = window.action ?? {};
              const end = performance.now();
              if (
                id !== code ||
                !(down <= sent && sent <= received && received <= end)
              ) {
                return reject(
                  new Error("missing trusted detail action or response"),
                );
              }
              const ms = (n) => +n.toFixed(3);
              resolve({
                before_ipc_ms: ms(sent - down),
                ipc_ms: ms(received - sent),
                after_ipc_ms: ms(end - received),
                pointer_to_paint_ms: ms(end - down),
              });
            }),
          ),
        ),
      code,
    );
    report("detail", i, start, code, 1, {
      ...timings,
      driver_click_ms: +dispatched.toFixed(3),
    });
  }
  await query(id(0), 1);
  await page.locator(".event-row").click();
  await page.waitForFunction(
    () =>
      document.querySelector(".event-head code")?.textContent === "LAB-00000",
  );
  for (let i = -3; i < samples; i++) {
    await page.getByRole("button", { name: "展开图谱" }).waitFor();
    const start = performance.now();
    await click("展开图谱");
    await page.waitForFunction(
      () =>
        document.querySelectorAll(".graph-node,.graph-hub").length === 120 &&
        document
          .querySelector(".graph-pane .graph-meta")
          ?.textContent.includes("240 条有向边"),
    );
    await painted(page);
    await page.locator(".graph-edge rect").first().click();
    await page.getByRole("dialog").waitFor();
    report("graph", i, start, "LAB-00000", 240);
    await page.keyboard.press("Escape");
    if (i === 0) {
      await shot("benchmark-graph");
      await click("表格");
      await page
        .locator(".graph-pane tbody tr")
        .nth(239)
        .waitFor({ state: "attached" });
      assert.equal(await page.locator(".graph-pane tbody tr").count(), 240);
    }
    await click("事件详情");
  }
} catch (error) {
  if (h) await h.shot("benchmark-failure").catch(() => {});
  throw error;
} finally {
  await release();
}
