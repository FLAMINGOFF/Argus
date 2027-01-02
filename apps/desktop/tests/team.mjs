import { strict as assert } from "node:assert";
import { harness } from "./harness.mjs";
const { proc, shot, button, click, see, browser, page, errors, external } =
  await harness();
page.setDefaultTimeout(10000);
const endpoint = process.env.ARGUS_TEST_TEAM;
const nav = (name) => page.locator("nav").getByRole("button", { name }).click();
const signIn = async () => {
  await click("Connect to team");
  await page.getByLabel("Team service URL").fill(endpoint);
  await click("Check server");
  await see("Check the sign-in domains");
  await click("Sign in with browser");
  await see("Team intelligence");
  await page.locator(".team-article").waitFor();
};
const leave = async () => {
  await page
    .locator("header")
    .getByRole("button", { name: "Sign out" })
    .click();
  await see("Choose a workspace");
};
try {
  await page.goto("https://argus.localhost/");
  await click("English");
  await signIn();
  await see("Orchid");
  await see("Reviewer");
  assert.equal(await button("Members and budget").count(), 0);
  await shot("team-intelligence");
  await click("Compare revisions");
  await page.getByText("Affected tasks", { exact: false }).waitFor();
  await page.keyboard.press("Escape");
  await click("Graph relations");
  await page.locator("dialog .list-row").first().waitFor();
  await page.locator("dialog .list-row").first().click();
  await page
    .getByPlaceholder("Visible to team members")
    .fill("Reviewed both releases, see inventory.");
  await click("Save note");
  await page
    .locator(".team-article p.original")
    .filter({ hasText: "Reviewed both releases" })
    .waitFor();
  await click("View tasks");
  await page.locator(".list-row").filter({ hasText: "macos" }).first().click();
  await see("Review evidence");
  await page
    .getByLabel("Evidence and rationale")
    .fill("Checked observed installed version against version 2.");
  await shot("team-review");
  await click("Record decision");
  await page
    .locator("dialog .team-paper p.original")
    .filter({ hasText: "Checked observed installed version" })
    .waitFor();
  await page.locator("dialog").getByText("Verified", { exact: true }).waitFor();
  await page.keyboard.press("Escape");
  await nav("Intelligence");
  await click("Import team evidence");
  await click("Paste text");
  const sample = {
    product: "Juniper",
    advisory_id: "JUN-443",
    events: [
      {
        kind: "advisory",
        evidence_id: "jun-r1",
        source: "Juniper test",
        observed_at: "2024-12-31T12:30:00Z",
        text: "Public exercise",
      },
    ],
  };
  await page.getByLabel("Evidence to review").fill(JSON.stringify(sample));
  await click("Preview locally");
  await see("Complete input");
  assert(await button("Send for team preview").isDisabled());
  await page.getByLabel("I reviewed the full input").check();
  await click("Send for team preview");
  await see("The preview is now on the server");
  await shot("team-upload");
  await click("Commit import");
  await see("JUN-443");
  await nav("Reports");
  await click("Generate report");
  await see("Report ready");
  await see("Team evidence summary");
  assert(
    await page
      .locator("article")
      .filter({ hasText: "Superseded" })
      .getByRole("button", { name: "Export aggregate" })
      .isDisabled(),
  );
  await page.getByRole("button", { name: "Export aggregate" }).first().click();
  await see("Aggregate saved");
  await leave();
  await signIn();
  assert.equal(await button("Import team evidence").count(), 0);
  await nav("Members and budget");
  await see("Memberships");
  await click("Add member");
  await page.getByLabel("OIDC subject").fill("limited-user");
  await page.getByLabel("Business role").selectOption("analyst");
  await page.getByLabel("Allow aggregate exports").check();
  assert(await button("Save access").isDisabled());
  await page.getByLabel("I verified").check();
  await click("Save access");
  await see("limited-user");
  await page.locator(".list-row").filter({ hasText: "limited-user" }).click();
  await page.getByLabel("Active membership").uncheck();
  await page.getByLabel("I verified").check();
  await click("Revoke access");
  await see("Revoked");
  await page.getByLabel("Daily cap").fill("1000");
  await page.getByLabel("Monthly cap").fill("28000");
  await click("Save budget");
  await see("Budget saved");
  await shot("team-members");
  await nav("Sources and jobs");
  await page
    .locator(".team-line")
    .filter({ hasText: "CISA KEV" })
    .getByRole("button", { name: "Enable" })
    .click();
  await page
    .locator(".team-line")
    .filter({ hasText: "CISA KEV" })
    .getByRole("button", { name: "Sync now" })
    .click();
  await click("Cancel");
  await see("cancelled");
  await nav("Audit log");
  await see("reports.export");
  const audit = page.getByRole("region", { name: "Audit log" });
  await button("Export audit page").focus();
  await page.keyboard.press("Tab");
  assert(await audit.evaluate((el) => el === document.activeElement));
  await click("Export audit page");
  await see("Audit page saved");
  await shot("team-audit");
  await leave();
  await signIn();
  await see("Reader");
  for (const name of [
    "Import team evidence",
    "Save note",
    "Members and budget",
    "Audit log",
  ]) {
    assert.equal(await button(name).count(), 0);
  }
  await nav("Reports");
  await page.locator("article").first().waitFor();
  assert.equal(await button("Export aggregate").count(), 0);
  assert.equal(await button("Generate report").count(), 0);
  await nav("Intelligence");
  await page.setViewportSize({ width: 390, height: 820 });
  await page.locator(".team-article").waitFor();
  assert(
    await page
      .locator(".team-page")
      .evaluate((el) => el.scrollWidth <= el.clientWidth + 1),
  );
  await shot("team-compact");
  await click("Navigation");
  await page.locator("aside.reveal").waitFor();
  await page.keyboard.press("Escape");
  await page.locator("aside.reveal").waitFor({ state: "detached" });
  await page.locator(".hamburger:focus").waitFor();
  await page.locator(".team-article").waitFor();
  await click("Navigation");
  await nav("Task review");
  await page.locator(".list-row").filter({ hasText: "macos" }).first().click();
  await see("Decision history");
  assert.equal(await button("Record decision").count(), 0);
  await page.keyboard.press("Escape");
  await leave();
  assert.deepEqual(errors, []);
  assert.deepEqual(external, []);
  console.log(
    "PASS team desktop / reviewer, admin and reader / compare, graph, note, review / explicit upload / redacted export / revoke / jobs / audit / mobile / no WebView network",
  );
} catch (e) {
  console.error(errors, external);
  console.error((await page.locator("body").innerText()).slice(-1300));
  await shot("team-failure");
  throw e;
} finally {
  proc.stdin.end();
  await browser.close();
}
