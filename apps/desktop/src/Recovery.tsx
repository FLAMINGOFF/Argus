import { useState } from "react";
import { ArchiveRestore, Download, FileLock2, Trash2 } from "lucide-react";
import { connect, type Workspace } from "./api";
import { errorLabel, Group, Load, Modal, type T, useData, useUI } from "./ui";

type Diagnostics = {
  schema: number;
  last_success?: string;
  lag_seconds?: number;
  quarantined: number;
  attachments: number;
  revisions: number;
  snapshots: number;
  notes: number;
  open: number;
  export_failures: number;
  reserved_micro_usd: number;
  failed_jobs: number;
};
type FileReceipt = { digest: string; bytes: number };
declare module "./api" {
  interface Commands {
    backup: [
      { passphrase: string },
      FileReceipt & { at: string; files: number; schema: number },
    ];
    restore: [{ name: string; passphrase: string }, Workspace];
    delete_workspace: [{ confirmation: string }, boolean];
    diagnostic_counts: [{}, Diagnostics];
    export_diagnostics: [{}, FileReceipt];
  }
}
export function Restore({
  t,
  enter,
  setBusy,
  busy,
}: {
  t: T;
  enter: (w: Workspace) => void;
  setBusy: (b: boolean) => void;
  busy: boolean;
}) {
  const [name, setName] = useState(""),
    [phrase, setPhrase] = useState(""),
    [error, fail] = useState<unknown>();
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault();
        if (busy) return;
        fail(null);
        setBusy(true);
        setPhrase("");
        connect("")("restore", { name: name.trim(), passphrase: phrase })
          .then(enter)
          .catch(fail)
          .finally(() => setBusy(false));
      }}
    >
      <p className="muted">
        {t(
          "选择 Argus 加密备份（.age）。校验通过后将在本机创建新工作区，联网和模型均关闭。原有工作区保持不变。",
          "Choose an encrypted Argus backup (.age). A verified copy opens in a new offline workspace with models disabled. Existing workspaces are preserved.",
        )}
      </p>
      <label>
        {t("新工作区名称", "New workspace name")}
        <input
          required
          autoFocus
          maxLength={64}
          value={name}
          disabled={busy}
          onChange={(e) => setName(e.target.value)}
        />
      </label>
      <label>
        {t("备份口令", "Backup passphrase")}
        <input
          type="password"
          required
          maxLength={1024}
          autoComplete="off"
          disabled={busy}
          value={phrase}
          onChange={(e) => setPhrase(e.target.value)}
        />
      </label>
      {error != null && (
        <p role="alert" className="danger">
          {errorLabel(t, error)}
        </p>
      )}
      <button className="primary" disabled={busy || !name.trim() || !phrase}>
        <ArchiveRestore />
        {busy
          ? t("正在校验…", "Verifying…")
          : t("选择备份并恢复", "Choose backup and restore")}
      </button>
    </form>
  );
}
export function LocalData() {
  const { call, home, t, workspaceName, leave, cycle, format, notify, fail } =
    useUI();
  const counts = useData(() => call("diagnostic_counts", {}), [cycle]);
  const [modal, show] = useState<"backup" | "remove">(),
    [a, first] = useState(""),
    [b, second] = useState(""),
    [confirm, setConfirm] = useState(""),
    [error, setError] = useState<unknown>(),
    [busy, setBusy] = useState(false),
    [receipt, saved] = useState<FileReceipt>();
  const clear = () => {
    first("");
    second("");
    setConfirm("");
    setError(null);
  };
  const close = () => {
    if (!busy) {
      clear();
      show(undefined);
    }
  };
  const c = counts.data;
  return (
    <Group
      title={t("本机数据与备份", "Local data and backups")}
      note={"SQLite · " + t("结构版本", "Schema") + " " + (c?.schema ?? "")}
    >
      {!c ? (
        <Load {...counts} />
      ) : (
        <>
          <dl className="health-grid">
            {[
              [t("证据修订", "Revisions"), c.revisions],
              [t("清单快照", "Snapshots"), c.snapshots],
              [t("论文原件", "Originals"), c.attachments],
              [t("笔记", "Notes"), c.notes],
              [t("待处理", "Open"), c.open],
              [t("隔离条目", "Quarantined"), c.quarantined],
              [t("同步失败", "Failed jobs"), c.failed_jobs],
              [t("导出失败", "Export failures"), c.export_failures],
            ].map(([name, n]) => (
              <div key={name}>
                <dt>{name}</dt>
                <dd>{n}</dd>
              </div>
            ))}
          </dl>
          <dl className="figures">
            {[
              [
                t("最近成功采集", "Last successful run"),
                format(c.last_success ?? undefined),
              ],
              [
                t("采集延迟", "Lag"),
                c.lag_seconds == null
                  ? "—"
                  : Math.floor(c.lag_seconds / 60) + " min",
              ],
              [
                t("预算预留", "Reserved"),
                "$" + (c.reserved_micro_usd / 1e6).toFixed(6),
              ],
            ].map(([name, value]) => (
              <div key={name}>
                <dt>{name}</dt>
                <dd>{value}</dd>
              </div>
            ))}
          </dl>
        </>
      )}
      <p className="muted small">
        {t(
          "诊断文件仅含版本、时间及运行计数，不含工作区名称、正文、路径或凭据。仅在你选择后写入本机。",
          "Diagnostics include versions, timestamps and counters only. No workspace names, text, paths or credentials. Saved locally on request.",
        )}
      </p>
      <div className="row wrap">
        <button
          onClick={() =>
            call("export_diagnostics", {})
              .then((r) => {
                saved(r);
                notify(t("已导出脱敏诊断", "Redacted diagnostics saved"));
              })
              .catch(fail)
          }
        >
          <Download />
          {t("导出脱敏诊断", "Export diagnostics")}
        </button>
        {!home.demo && (
          <>
            <button onClick={() => show("backup")}>
              <FileLock2 />
              {t("创建加密备份", "Create encrypted backup")}
            </button>
            <button
              className="quiet danger apart"
              onClick={() => show("remove")}
            >
              <Trash2 />
              {t("删除工作区", "Delete workspace")}
            </button>
          </>
        )}
      </div>
      {receipt && (
        <p className="file-receipt" role="status">
          {receipt.bytes} B · SHA-256 <code>{receipt.digest}</code>
        </p>
      )}
      {modal === "backup" && (
        <Modal
          close={close}
          title={t("创建加密备份", "Create encrypted backup")}
        >
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              if (busy || a !== b) return;
              clear();
              setBusy(true);
              call("backup", { passphrase: a })
                .then((r) => {
                  saved(r);
                  show(undefined);
                  notify(t("加密备份已保存", "Encrypted backup saved"));
                })
                .catch(setError)
                .finally(() => setBusy(false));
            }}
          >
            <p>
              {t(
                "备份包含工作区数据库、历史记录、私密笔记和原件，不含系统凭据。请在工作区目录外另存 .age 文件。",
                "Includes this database, history, private notes and originals. System credentials stay in the OS vault. Save the .age file outside the workspace.",
              )}
            </p>
            <p className="muted">
              {t(
                "请使用至少 12 个字符的独立口令并另行保存。丢失口令后无法恢复。",
                "Use a unique passphrase of 12 or more characters and keep it separately. A lost passphrase cannot be recovered.",
              )}
            </p>
            <label>
              {t("新口令", "New passphrase")}
              <input
                type="password"
                autoComplete="new-password"
                required
                value={a}
                maxLength={1024}
                disabled={busy}
                onChange={(e) => first(e.target.value)}
              />
            </label>
            <label>
              {t("确认口令", "Repeat passphrase")}
              <input
                type="password"
                autoComplete="new-password"
                required
                value={b}
                maxLength={1024}
                disabled={busy}
                onChange={(e) => second(e.target.value)}
              />
            </label>
            {b && a !== b && (
              <span className="danger">
                {t("两次口令不一致", "Passphrases do not match")}
              </span>
            )}
            {error != null && (
              <p role="alert" className="danger">
                {errorLabel(t, error)}
              </p>
            )}
            <div className="right">
              <button
                className="primary"
                disabled={busy || Array.from(a.trim()).length < 12 || a !== b}
              >
                {busy
                  ? t("正在加密…", "Encrypting…")
                  : t("选择保存位置", "Choose backup location")}
              </button>
            </div>
          </form>
        </Modal>
      )}
      {modal === "remove" && (
        <Modal
          close={close}
          title={t(
            "永久删除本机工作区",
            "Permanently delete this local workspace",
          )}
        >
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              if (busy || confirm !== workspaceName) return;
              setBusy(true);
              setError(null);
              call("delete_workspace", { confirmation: confirm })
                .then(leave)
                .catch(setError)
                .finally(() => setBusy(false));
            }}
          >
            <p>
              {t(
                "将永久删除这里的证据、原件、笔记、索引、缓存、升级副本及本机凭据。已导出文件、独立备份和团队数据将保留。此操作无法撤销。",
                "This permanently removes evidence, originals, notes, indexes, caches, upgrade copies and credentials for this workspace. Exports, separate backups and team data are retained. This cannot be undone.",
              )}
            </p>
            <label>
              {t("输入工作区全名确认", "Type the workspace name to confirm")} ·{" "}
              {workspaceName}
              <input
                required
                autoComplete="off"
                value={confirm}
                onChange={(e) => setConfirm(e.target.value)}
              />
            </label>
            {error != null && (
              <p role="alert" className="danger">
                {errorLabel(t, error)}
              </p>
            )}
            <div className="right">
              <button type="button" onClick={close}>
                {t("取消", "Cancel")}
              </button>
              <button
                className="danger"
                disabled={busy || confirm !== workspaceName}
              >
                <Trash2 />
                {t("确认永久删除", "Permanently delete")}
              </button>
            </div>
          </form>
        </Modal>
      )}
    </Group>
  );
}
