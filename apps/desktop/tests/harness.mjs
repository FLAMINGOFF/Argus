import { chromium } from "playwright";
import { spawn, execFileSync } from "node:child_process";
import { createInterface } from "node:readline";
import { existsSync, mkdirSync } from "node:fs";
import { resolve, sep } from "node:path";
import { strict as assert } from "node:assert";

export async function harness({ fixture, sources = false } = {}) {
  const root = resolve("../.."),
    out = resolve(root, "artifacts/ui");
  mkdirSync(out, { recursive: true });
  if (!fixture)
    execFileSync(
      "cargo",
      ["build", "--locked", "-p", "argus-application", "--example", "ipc"],
      { cwd: root, stdio: "inherit" },
    );
  const binary = fixture
    ? "target/release/examples/benchmark"
    : "target/debug/examples/ipc";
  const proc = spawn(
    resolve(root, binary + (process.platform === "win32" ? ".exe" : "")),
    fixture
      ? ["serve", fixture]
      : ["--concurrent", ...(sources ? ["--fixture-sources"] : [])],
    {
      stdio: ["pipe", "pipe", "inherit"],
    },
  );
  const pending = new Map();
  let sequence = 0;
  createInterface({ input: proc.stdout }).on("line", (s) => {
    const [key, result] = fixture
      ? [pending.keys().next().value, JSON.parse(s)]
      : JSON.parse(s);
    pending.get(key)(result);
    pending.delete(key);
  });
  const ipc = (input) =>
    new Promise((resolve) => {
      const key = ++sequence;
      pending.set(key, resolve);
      proc.stdin.write(JSON.stringify(fixture ? input : [key, input]) + "\n");
    });
  const browser = await chromium.launch({
    executablePath:
      process.env.CHROME_BIN ??
      ["/usr/bin/chromium", "/usr/bin/google-chrome"].find((p) =>
        existsSync(p),
      ),
    headless: true,
  });
  const page = await browser.newPage({
    viewport: { width: 1440, height: 920 },
    locale: "zh-CN",
    colorScheme: "light",
    reducedMotion: "reduce",
  });
  const errors = [],
    external = [];
  page.setDefaultTimeout(fixture ? 15000 : 6000);
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (m.type() === "error") console.error(m.text());
  });
  await page.route("**/*", async (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== "https://argus.localhost") {
      external.push(url.origin);
      return route.abort();
    }
    const file = resolve(
      "dist",
      "." + url.pathname + (url.pathname === "/" ? "index.html" : ""),
    );
    assert(file.startsWith(resolve("dist") + sep));
    await route.fulfill({ path: file });
  });
  await page.exposeFunction("argusTestRequest", ipc);
  await page.addInitScript(() => {
    window.__TAURI_INTERNALS__ = {
      invoke: async (name, { input }) => {
        if (name !== "request") throw Error(name);
        const result = await window.argusTestRequest(input);
        if (result.Err) throw result.Err;
        return result.Ok;
      },
    };
  });
  const shot = (name) =>
    page.screenshot({
      path: resolve(out, name + ".png"),
      animations: "disabled",
    });
  const button = (name) => page.getByRole("button", { name });
  const see = async (text) =>
    page.getByText(text).filter({ visible: true }).first().waitFor();
  const click = async (name) => button(name).first().click();

  return {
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
  };
}
