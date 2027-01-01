async (second) => {
  // Only invoked by --offline-check UUID. Use visible operations in the actual
  // installed WebView and data from this profile, with no external URLs.
  let step = 0;
  const el = (s) => document.querySelector(s);
  const wait = async (find) => {
    const expires = Date.now() + 15000;
    while (Date.now() < expires) {
      const ready = find();
      if (ready) return ready;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    throw Error("installation check timed out");
  };
  const button = (selector, name) => wait(() => Array.from(
    document.querySelectorAll(selector)).find(b => !b.disabled && b.textContent.includes(name)));
  try {
    (await button(".choices button", "体验演示")).click();
    step=1;
    const code=(await wait(()=>el(".event-head code"))).textContent;
    const original=(await wait(()=>el(".detail blockquote"))).textContent;
    step=2;
    (await wait(()=>el(".timeline-list button:first-child"))).click();
    await wait(()=>el(".timeline-list button:first-child.active") && el(".detail blockquote") &&
        el(".detail blockquote").textContent!==original);
    step=3;
    el(".timeline .link").click();
    await wait(()=>el(".detail tbody tr") && el(".detail blockquote").textContent===original);
    step=4;
    el(".global-search").click();
    const input=await wait(()=>el("dialog input"));
    const set=(value)=>{
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(input,value);
      input.dispatchEvent(new Event("input",{bubbles:true}));
    };
    set("ZZZ-NONMATCH-000");
    await wait(()=>el("dialog .placeholder") && !el("dialog .list-row"));
    set(code);
    (await wait(()=>Array.from(document.querySelectorAll("dialog .list-row")).find(b=>b.textContent.includes(code)))).click();
    await wait(()=>!el("dialog") && el(".event-head code")?.textContent===code);
    step=5;
    (await button("nav button","安全简报")).click();
    if (!second) (await button("main button","生成简报")).click();
    await wait(()=>el(".report .break")?.textContent.includes("SHA-256"));
    step=6;
    (await button(".report button","导出公开版")).click();
    await wait(()=>el(".public-copy"));
    step=7;
    if (!second) (await button("dialog button","保存到文件")).click();
    await wait(()=>el(".artifact-list")?.textContent.includes("保存成功"));
    step=8;
    if (!el(".artifact-list")?.textContent.includes("SHA-256")) throw Error("missing receipt");
    step=9;
  } finally {
    await window.__TAURI_INTERNALS__.invoke("finish_install_check",{step});
  }
}
