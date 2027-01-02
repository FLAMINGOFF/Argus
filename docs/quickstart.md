# Argus 7.0.0 quick start

Use Argus to find what changed in an advisory and compare each supported platform or package with your own evidence. The personal workspace runs offline with no account, database server, model or API key. The desktop application does not scan hosts, execute advisory content or install updates.

## Open the demo

Use a build from a trusted source. Check the package hash and the platform test record before installation. These are evaluation builds. The Windows installer is unsigned and the Apple Silicon application uses an ad hoc signature without Developer ID or notarization. Use an isolated evaluation machine and follow the operating system's trust policy.

- On Windows x64, run the NSIS installer for your user account. The application needs Microsoft Edge WebView2 Runtime. Install the runtime first for an offline evaluation.
- On Apple Silicon, use an arm64 DMG built on macOS. Copy Argus.app to Applications and launch it from there. See the [build and installation checks](build.md) for the current verification scope.
- Choose **English** in the launcher. Select **Explore demo**. The demo has a fixed Melbourne clock and its own database. Inside a workspace you can also choose **设置与诊断 → 界面语言 → English → 保存偏好**.

In the fictional SC-042 timeline, compare 28 December 2026 at 09:00 with 29 December at 08:30. The first notice accepts 4.8.3 on both platforms. The correction requires 4.8.4 only on macOS. Follow **Compare revisions**, **Open graph** or **Related tasks** to inspect the underlying evidence. Choose **Back to latest** to see a subsequent inventory verify the Mac update. Historical views are read-only.

## Try a new workspace

Choose **Switch workspace → Create a local workspace**. Give it a name. Keep networking and models off. In **Settings**, set **Language** to English and save. For each file below, click **Import data**, select the format, choose the local file, click **Preview import** and inspect the counts before **Save import**. Alternatively, paste the UTF-8 contents. Keep the model and redistribution boxes clear.

|File|Format|Expected observation|
|---|---|---|
|[01-advisory.json](../examples/quickstart/01-advisory.json)|Vendor advisory · JSON|One Lumen Memo advisory, no inventory yet|
|[02-inventory.csv](../examples/quickstart/02-inventory.csv)|Device inventory · CSV|lab-red is open at priority P1. lab-blue is unaffected. lab-green has no version and needs review.|
|[03-follow-up.csv](../examples/quickstart/03-follow-up.csv)|Device inventory · CSV|lab-red is verified at 1.3.0. lab-green is below the affected range. lab-blue remains unaffected.|

Go to **Tasks** and open lab-red to see the decision history. Importing the earlier inventory again cannot reverse the newer observation. The affected range includes 1.2.0 and excludes 1.3.0. All three files are synthetic. The example.invalid reference is deliberately unreachable.

Press **Ctrl+K** or **Cmd+K** and type LM-017. In **Intelligence**, try **Filters** with source vendor/LumenLab and product Lumen Memo. Publication dates use UTC, inclusive at the start and exclusive at the end. Choose the row with **Enter**, return with **Esc**, and clear the filters with **Reset**.

Quick search follows the highlighted row as you move with the arrow keys. While a new query loads, the previous results are unavailable. **Esc** dismisses the open dialog or navigation drawer first. It keeps a private note in the editor. Save the note before changing advisories or closing the detail pane.

## Reports and data

- Open **Reports** and use **Generate** for the last due period. A report can be empty when the evidence was first seen after its cutoff. The next launch catches up on missed periods. Review the public preview and exclusions before saving a PDF, editable DOCX or Markdown file. The exercise omits redistribution rights intentionally.
- In **Settings**, use **Create encrypted backup**. Choose a unique passphrase of at least 12 characters and keep it separately. Restore from the launcher into a new workspace. A restore starts offline with models disabled. API credentials and previously exported files are outside the backup.
- Local databases, temporary snapshots and attachments rely on your OS account and disk protection. Use full-disk encryption. Deleting a workspace does not recall previously exported copies. See [data handling](data.md).

## Optional connections

Enable only approved sources, check each licence and then turn on networking in **Settings**. A source outage leaves its last good data in place. A score or a known exploitation record never establishes a compromise of a particular device.

With an authorised local provider, save a loopback HTTP endpoint and the exact model ID. Test the saved connection. Open **Assisted analysis → Preview model input** and review excerpts before sending. Cloud use requires explicit permission, a project key in the system credential store and configured prices and limits. Use **View analysis version** to compare earlier results. A cache hit selects the previously accepted answer to that task. The ledger estimates this application's costs only. Unknown charges require reconciliation.

For a managed team, choose **Connect to team**, check the HTTPS server and identity-provider domains, and sign in with the system browser. Team evidence becomes visible to authorised members only after explicit upload. The service requires [separate deployment](../deploy/README.md). To leave a team session use **Sign out**. No team service is needed for the exercise above.

## Development

Install Rust 1.94 with rustup, Node.js 24 and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. From the repository root run the following.

~~~sh
cd apps/desktop
npm ci
npm run tauri -- dev
~~~

For a clean offline test of the exercise, build the frontend with npm run build and run npm run test:quickstart with a local Chrome or Chromium executable configured in CHROME_BIN. The test drives the production frontend through a Rust IPC harness and a temporary database. For full testing, packages and platform-specific prerequisites, see [testing](testing.md), [builds](build.md) and [known limitations](limits.md).
