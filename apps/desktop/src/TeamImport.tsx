import { useState } from "react";
import {
  ArrowRight,
  CloudUpload,
  Eye,
  FileCheck,
  FileText,
  FolderOpen,
} from "lucide-react";
import { Modal, errorLabel } from "./ui";
import { ErrorText, transport, useTeam } from "./teamApi";
import type { Issue, Preview, Stats } from "./api";

type Local = {
  preview: string;
  digest: string;
  input: string;
  articles: number;
  components: number;
  issues: Issue[];
};
export function TeamImport({ close }: { close: () => void }) {
  const { space, t, api, notify, refresh, who } = useTeam();
  const [format, choose] = useState("stream"),
    [paste, switchMode] = useState(false),
    [text, edit] = useState(""),
    [project, assign] = useState(""),
    [share, grant] = useState(false),
    [local, stage] = useState<Local>(),
    [accept, agree] = useState(false),
    [server, set] = useState<Preview>(),
    [error, fail] = useState<unknown>(),
    [busy, wait] = useState(false);
  const needsProject = [
    "cyclonedx",
    "spdx",
    "npm_lock",
    "cargo_lock",
    "uv_lock",
  ].includes(format);
  async function proceed() {
    if (busy) return;
    wait(true);
    fail(null);
    try {
      if (server) {
        const result = await api<Stats>(
          "commit",
          { preview_id: server.id, hash: server.hash },
          undefined,
          server.id,
        );
        notify(
          t("已保存修订和清单", "Saved revisions and components") +
            " · " +
            result.added +
            " / " +
            result.components,
        );
        refresh();
        close();
      } else if (local && accept) {
        const res = await transport<Preview>(
          "upload",
          { team: space.id, preview: local.preview, digest: local.digest },
          local.preview,
        );
        set(res);
      } else if (!local) {
        const res = await transport<Local>("prepare", {
          team: space.id,
          options: {
            format,
            input: paste ? text : undefined,
            project: needsProject ? project.trim() : "",
            allow_exchange: share,
          },
        });
        stage(res);
      }
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  const p = server ?? local;
  return (
    <Modal
      title={t("导入团队资料", "Import team evidence")}
      close={() => !busy && close()}
      wide
    >
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          void proceed();
        }}
      >
        <div className="steps">
          {[
            t("选择资料", "Choose data"),
            t("本机核对", "Local review"),
            t("团队预览", "Team preview"),
          ].map((v, i) => (
            <span
              key={v}
              aria-current={
                i === (server ? 2 : local ? 1 : 0) ? "step" : undefined
              }
            >
              {i + 1} · {v}
            </span>
          ))}
        </div>
        <div className="notice break">
          <b>{space.name}</b> · {who.server}
          <p>
            {server
              ? t(
                  "预览已发往团队服务，15 分钟内可提交。取消后仍会短暂保留，过期后不能入库。",
                  "The preview is now on the server. It expires after 15 minutes even if you close this window.",
                )
              : t(
                  "只有确认后才发送所示文件或文字。请移除用户、路径和密钥等无关字段。",
                  "Only the reviewed input will be sent after confirmation. Remove personal data, paths and credentials.",
                )}
          </p>
        </div>
        {!local ? (
          <>
            <div className="columns">
              <label>
                {t("资料格式", "Input format")}
                <select value={format} onChange={(e) => choose(e.target.value)}>
                  {Object.entries({
                    stream: t("公告与清单事件流", "Advisory stream"),
                    vendor: t("厂商公告 JSON", "Vendor JSON"),
                    kev: "CISA KEV",
                    cve: "CVE",
                    ghsa: "GHSA",
                    osv: "OSV",
                    device_csv: t("软件清单 CSV", "Inventory CSV"),
                    device_json: t("软件清单 JSON", "Inventory JSON"),
                    cyclonedx: "CycloneDX",
                    spdx: "SPDX",
                    npm_lock: "package-lock.json",
                    cargo_lock: "Cargo.lock",
                    uv_lock: "uv.lock",
                  }).map(([id, name]) => (
                    <option key={id} value={id}>
                      {name}
                    </option>
                  ))}
                </select>
              </label>
              {needsProject && (
                <label>
                  {t("项目代号", "Project ID")}
                  <input
                    required
                    value={project}
                    onChange={(e) => assign(e.target.value)}
                  />
                </label>
              )}
            </div>
            <div className="row wrap">
              <button
                type="button"
                aria-pressed={!paste}
                onClick={() => switchMode(false)}
              >
                <FolderOpen />
                {t("选择文件", "Choose file")}
              </button>
              <button
                type="button"
                aria-pressed={paste}
                onClick={() => switchMode(true)}
              >
                <FileText />
                {t("粘贴文本", "Paste text")}
              </button>
            </div>
            {paste && (
              <label>
                {t("待核对内容", "Evidence to review")}
                <textarea
                  rows={7}
                  required
                  value={text}
                  onChange={(e) => edit(e.target.value)}
                />
              </label>
            )}
            <label className="check">
              <input
                type="checkbox"
                checked={share}
                onChange={(e) => grant(e.target.checked)}
              />
              {t(
                "已获得将这些公告纳入外发脱敏统计的授权",
                "These advisories may be included in exported aggregate counts",
              )}
            </label>
          </>
        ) : (
          <>
            <div className="row wrap">
              <span>
                {t("公告修订", "Revisions")} · {p!.articles}
              </span>
              <span>
                {t("组件", "Components")} · {p!.components}
              </span>
              <span>
                {t("问题", "Issues")} · {p!.issues.length}
              </span>
              {server && (
                <span>
                  {t("重复", "Duplicates")} · {server.duplicates}
                </span>
              )}
            </div>
            <small className="break">SHA-256 · {local.digest}</small>
            <label>
              {t("完整原始内容", "Complete input")}
              <textarea readOnly rows={8} value={local.input} />
            </label>
            {p!.issues.slice(0, 20).map((issue, i) => (
              <small key={i} className="danger">
                #{issue.row} · {errorLabel(t, issue, true)}
              </small>
            ))}
            {!server && (
              <label className="check">
                <input
                  type="checkbox"
                  checked={accept}
                  onChange={(e) => agree(e.target.checked)}
                />
                {t(
                  "已检查完整内容，允许发送至该团队",
                  "I reviewed the full input and authorize sending it to this team",
                )}
              </label>
            )}
          </>
        )}
        <ErrorText error={error} />
        <div className="row between wrap">
          {local && !server ? (
            <button
              type="button"
              onClick={() => {
                stage(undefined);
                agree(false);
                fail(null);
              }}
              disabled={busy}
            >
              {t("重新选择", "Start over")}
            </button>
          ) : (
            <span />
          )}
          <button
            className="primary"
            disabled={
              busy ||
              (!!local && (!accept || local.articles + local.components === 0))
            }
          >
            {server ? (
              <>
                <FileCheck />
                {t("确认入库", "Commit import")}
              </>
            ) : local ? (
              <>
                <CloudUpload />
                {t("发送至团队预览", "Send for team preview")}
              </>
            ) : (
              <>
                <Eye />
                {t("在本机预览", "Preview locally")}
              </>
            )}
            <ArrowRight />
          </button>
        </div>
      </form>
    </Modal>
  );
}
