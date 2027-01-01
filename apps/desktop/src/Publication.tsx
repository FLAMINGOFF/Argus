import { useState } from "react";
import { Download, ShieldCheck, RefreshCw } from "lucide-react";
import { useUI, useData, Modal, Load, errorLabel } from "./ui";
import type { Failure } from "./api";
type Rights = {
  reference: string;
  analysis: boolean;
  exchange: boolean;
  block_ai: boolean;
  block_copy: boolean;
};
type Format = "pdf" | "docx" | "markdown";
type Artifact = {
  id: string;
  object: string;
  at: string;
  kind: string;
  digest?: string;
  result: string;
  bytes?: number;
};
export type Publication = {
  fingerprint: string;
  included: number;
  excluded: number;
  blocks: {
    style: "title" | "heading" | "body" | "caption" | "link";
    text: string;
  }[];
};
declare module "./api" {
  interface Commands {
    uses: [{ reference: string }, Rights];
    restrict: [
      { reference: string; block_ai: boolean; block_copy: boolean },
      Rights,
    ];
    publication: [{ id: string }, Publication];
    export_report: [
      { id: string; format: Format; fingerprint: string },
      Artifact,
    ];
    artifacts: [{}, Artifact[]];
  }
}
export function UseControl({ reference }: { reference: string }) {
  const { t, cycle, call, refresh, notify, fail } = useUI();
  const state = useData(() => call("uses", { reference }), [reference, cycle]);
  const [busy, wait] = useState(false);
  const p = state.data;
  if (!p || reference !== p.reference) return <Load {...state} />;
  function apply(next: Rights) {
    wait(true);
    call("restrict", {
      reference,
      block_ai: next.block_ai,
      block_copy: next.block_copy,
    })
      .then(() => {
        notify(t("本条证据的授权已更新", "Evidence permissions updated"));
        refresh();
      })
      .catch(fail)
      .finally(() => wait(false));
  }
  return (
    <details>
      <summary>
        <ShieldCheck />
        {t("本条资料的授权", "Use permissions")}
      </summary>
      <fieldset className="stack" disabled={busy}>
        <label className="check">
          <input
            type="checkbox"
            disabled={!p.analysis}
            checked={p.analysis && !p.block_ai}
            onChange={(e) => apply({ ...p, block_ai: !e.target.checked })}
          />
          {t("允许获准的模型分析", "Permit authorized analysis")}
        </label>
        <label className="check">
          <input
            type="checkbox"
            disabled={!p.exchange}
            checked={p.exchange && !p.block_copy}
            onChange={(e) => apply({ ...p, block_copy: !e.target.checked })}
          />
          {t("允许公开再分发", "Allow public redistribution")}
        </label>
        <small>
          {t(
            "撤销分析将清除引用该版的模型结果。恢复授权后需重新分析。来源限制仍适用，已导出的文件不受影响。",
            "Revoking analysis clears results citing this edition. Re-enable to analyze again. Source limits still apply. Existing exports are unchanged.",
          )}
        </small>
      </fieldset>
    </details>
  );
}
export function PublicBlocks({ doc }: { doc: Publication }) {
  return (
    <div className="public-copy">
      {doc.blocks.map(({ style, text }, i) =>
        style === "title" ? (
          <h2 key={i}>{text}</h2>
        ) : style === "heading" ? (
          <h3 key={i}>{text}</h3>
        ) : style === "body" ? (
          <p key={i}>{text}</p>
        ) : (
          <small key={i}>{text}</small>
        ),
      )}
    </div>
  );
}
export function ExportReport({ id, close }: { id: string; close: () => void }) {
  const { t, cycle, call, format, notify, refresh } = useUI();
  const state = useData(() => call("publication", { id }), [id, cycle]);
  const history = useData(() => call("artifacts", {}), [cycle]);
  const [kind, choose] = useState<Format>("pdf"),
    [error, fail] = useState<unknown>(),
    [busy, wait] = useState(false);
  const list = history.data?.filter((x) => x.object === id).slice(0, 5) ?? [];
  async function save() {
    if (!state.data) return;
    wait(true);
    fail(null);
    try {
      const saved = await call("export_report", {
        id,
        format: kind,
        fingerprint: state.data.fingerprint,
      });
      notify(
        t("已保存公开版", "Public copy saved") +
          " · " +
          saved.kind.toUpperCase(),
      );
    } catch (e) {
      if ((e as Failure).code !== "cancelled") fail(e);
    } finally {
      wait(false);
      refresh();
    }
  }
  const doc = state.data;
  return (
    <Modal wide close={close} title={t("导出公开版", "Export public copy")}>
      {doc ? (
        <div className="stack">
          <div className="row wrap between">
            <strong>
              {t("可公开来源", "Public sources")} {doc.included} ·{" "}
              {t("已排除", "Excluded")} {doc.excluded}
            </strong>
            <div className="segmented">
              {(["pdf", "docx", "markdown"] as const).map((f) => (
                <button
                  key={f}
                  aria-pressed={f === kind}
                  onClick={() => {
                    choose(f);
                    fail(null);
                  }}
                >
                  {f === "markdown" ? "Markdown" : f.toUpperCase()}
                </button>
              ))}
            </div>
          </div>
          <small>
            {t(
              "请核对预览。已过滤受限正文、私人笔记和设备清单。汇总计数涵盖所有来源。",
              "Review before saving. Restricted text, private notes and inventory are excluded. Totals cover all sources.",
            )}
          </small>
          <PublicBlocks doc={doc} />
          {error != null && (
            <p role="alert" className="danger">
              {errorLabel(t, error)}
            </p>
          )}
          <div className="row between wrap">
            <small>
              {t(
                "选择新的文件名，已有文件会保留。",
                "Choose a new name. Existing files are preserved.",
              )}
            </small>
            <button
              className="primary"
              disabled={busy || state.loading}
              onClick={save}
            >
              {error ? (
                <>
                  <RefreshCw />
                  {t("重试导出", "Retry export")}
                </>
              ) : (
                <>
                  <Download />
                  {t("保存到文件", "Save to file")}
                </>
              )}
            </button>
          </div>
          {list.length > 0 && (
            <div className="artifact-list">
              {list.map((a) => (
                <div key={a.id}>
                  <small>
                    {format(a.at, true)} · {a.kind.toUpperCase()} ·{" "}
                    {a.result === "saved"
                      ? t("保存成功", "Saved") + " · " + a.bytes + " B"
                      : errorLabel(t, { code: a.result })}
                  </small>
                  {a.digest && (
                    <small className="break">SHA-256 · {a.digest}</small>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      ) : (
        <Load {...state} />
      )}
    </Modal>
  );
}
