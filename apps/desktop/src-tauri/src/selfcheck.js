async function runInstallationCheck(second) {
  // Only invoked by --offline-check UUID. Use visible operations in the actual
  // installed WebView and data from this profile, with no external URLs.
  let step = 0;
  const el = (s) => document.querySelector(s);
  // A background WebView can defer short timers beyond the whole deadline.
  // React's commit, including a disabled button becoming active, is observable.
  // Recheck the predicate on expiry before reporting a missing state.
  let probe = 0;
  const wait = (find) =>
    new Promise((resolve, reject) => {
      probe += 1;
      const observer = new MutationObserver(() => check(false));
      const timer = setTimeout(() => check(true), 15000);
      function stop() {
        observer.disconnect();
        clearTimeout(timer);
      }
      function check(last) {
        try {
          const ready = find();
          if (ready) {
            stop();
            resolve(ready);
          } else if (last) {
            stop();
            reject(Error("installation check timed out"));
          }
        } catch (error) {
          stop();
          reject(error);
        }
      }
      observer.observe(document.documentElement, {
        subtree: true,
        childList: true,
        characterData: true,
        attributes: true,
      });
      check(false);
    });
  const button = (selector, name) =>
    wait(() =>
      Array.from(document.querySelectorAll(selector)).find(
        (b) => !b.disabled && b.textContent.includes(name),
      ),
    );
  try {
    (await button(".choices button", "体验演示")).click();
    step = 1;
    const code = (await wait(() => el(".event-head code"))).textContent;
    const original = (await wait(() => el(".detail blockquote"))).textContent;
    step = 2;
    (await wait(() => el(".timeline-list button:first-child"))).click();
    await wait(
      () =>
        el(".timeline-list button:first-child.active") &&
        el(".detail blockquote") &&
        el(".detail blockquote").textContent !== original,
    );
    step = 3;
    el(".timeline .link").click();
    await wait(
      () =>
        el(".detail tbody tr") &&
        el(".detail blockquote").textContent === original,
    );
    step = 4;
    el(".global-search").click();
    const input = await wait(() => el("dialog input"));
    const set = (value) => {
      Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      ).set.call(input, value);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    };
    set("ZZZ-NONMATCH-000");
    await wait(() => el("dialog .placeholder h3") && !el("dialog .list-row"));
    set(code);
    (
      await wait(() =>
        Array.from(document.querySelectorAll("dialog .list-row")).find((b) =>
          b.textContent.includes(code),
        ),
      )
    ).click();
    await wait(
      () => !el("dialog") && el(".event-head code")?.textContent === code,
    );
    // Also exercise the installed WebView's keyboard handler. Synthetic
    // keydowns do not activate the restored opener, so check cancellation too.
    const overview = await button("nav button", "今日概览");
    overview.click();
    await wait(() => overview.getAttribute("aria-current") === "page");
    overview.focus();
    el(".global-search").click();
    const field = await wait(() => el("dialog input"));
    await wait(() => el("dialog .list-row.active .ref")?.textContent === code);
    const enter = (isComposing) =>
      field.dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "Enter",
          isComposing,
          bubbles: true,
          cancelable: true,
        }),
      );
    if (document.activeElement !== field || !enter(true) || enter(false))
      throw Error("unexpected quick search activation");
    await wait(
      () =>
        !el("dialog") &&
        el(".event-head code")?.textContent === code &&
        el(".detail blockquote")?.textContent === original,
    );
    step = 5;
    (await button("nav button", "安全简报")).click();
    if (!second) {
      await wait(() =>
        el("main .placeholder h3")?.textContent.includes("还没有简报"),
      );
      (await button("main button", "生成简报")).click();
    }
    await wait(
      () =>
        el(".report-index .list-row.active") &&
        /SHA-256 · [0-9a-f]{64}/.test(el(".report .break")?.textContent || ""),
    );
    step = 6;
    (await button(".report button", "导出公开版")).click();
    await wait(() => el(".public-copy"));
    step = 7;
    if (!second) (await button("dialog button", "保存到文件")).click();
    await wait(() => el(".artifact-list")?.textContent.includes("保存成功"));
    step = 8;
    if (!el(".artifact-list")?.textContent.includes("SHA-256"))
      throw Error("missing receipt");
    step = 9;
  } finally {
    await window.__TAURI_INTERNALS__.invoke("finish_install_check", {
      step,
      probe,
      signals: [
        "dialog[open]",
        ".report",
        ".public-copy",
        ".artifact-list",
        ".danger",
        ".placeholder .spin",
        ".placeholder button",
        "dialog [role=alert]",
      ].reduce(
        (bits, selector, i) => (el(selector) ? bits | (1 << i) : bits),
        0,
      ),
    });
  }
}
