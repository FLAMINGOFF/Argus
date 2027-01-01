import { useState } from "react";
import {
  ArrowRight,
  BookOpen,
  ChevronLeft,
  ChevronRight,
  Download,
  FileUp,
  FolderOpen,
  Search,
} from "lucide-react";
import {
  Empty,
  errorLabel,
  Group,
  Load,
  Modal,
  Title,
  useData,
  useUI,
} from "./ui";
import { PublicBlocks, type Publication } from "./Publication";
import type { Failure } from "./api";
type Delivery = {
  result: string;
  name: string;
  files: Record<string, string>;
  included: number;
  skipped: number;
  at: string;
};
type Indicator = {
  id: string;
  pattern: string;
  valid_from: string;
  valid_until?: string;
  external_references: {
    source_name: string;
    external_id: string;
    url?: string;
  }[];
};
type TracePlan = {
  fingerprint: string;
  included: number;
  skipped: number;
  bytes: number;
  summary: string;
  bundle?: unknown;
  rows: { reason: string; reference: string; indicator?: Indicator }[];
};
type CardPlan = {
  fingerprint: string;
  reference: string;
  document: Publication;
  index: unknown;
  stem: string;
};
declare module "./api" {
  interface Commands {
    trace_preview: [{ references: string[] }, TracePlan];
    trace_export: [
      { references: string[]; fingerprint: string; verified: boolean },
      Delivery,
    ];
    archive_preview: [{ reference: string }, CardPlan];
    archive_folder: [{}, string | null];
    archive_grant: [{ revoke: boolean }, string | null];
    archive: [{ reference: string; fingerprint: string }, Delivery];
  }
}
function Result({ receipt }: { receipt: Delivery }) {
  const { t, format } = useUI();
  return (
    <section className="notice receipt">
      <h3>
        {receipt.result === "duplicate"
          ? t("相同内容已归档", "Already archived")
          : t("交接清单", "Delivery manifest")}
      </h3>
      <small>
        {receipt.name} · {format(receipt.at)} · {t("已写入", "Written")}{" "}
        {receipt.included} / {t("已跳过", "Skipped")} {receipt.skipped}
      </small>
      {Object.entries(receipt.files).map(([file, sha]) => (
        <small className="break" key={file}>
          {file} · SHA-256 <code>{sha}</code>
        </small>
      ))}
    </section>
  );
}
function Folder() {
  const { t, call, cycle, refresh, fail } = useUI();
  const label = useData(() => call("archive_folder", {}), [cycle]);
  return (
    <section className="folder">
      <FolderOpen />
      <div>
        <h3>{label.data ?? t("未授权归档目录", "No folder authorized")}</h3>
        <small>
          {t(
            "授权仅限本次应用会话。将 PDF 放入 Aether 已接入的文件夹。同名 JSON 供 Argus 查阅。",
            "Permission expires on exit. Choose a folder connected to Aether. The matching JSON is for Argus.",
          )}
        </small>
      </div>
      <div className="row wrap">
        {label.data && (
          <button
            onClick={() =>
              call("archive_grant", { revoke: true }).then(refresh).catch(fail)
            }
          >
            {t("撤销访问", "Revoke access")}
          </button>
        )}
        <button
          onClick={() =>
            call("archive_grant", { revoke: false }).then(refresh).catch(fail)
          }
        >
          {t("选择现有文件夹", "Choose folder")}
        </button>
      </div>
    </section>
  );
}
export function ArchiveCard({
  reference,
  close,
}: {
  reference: string;
  close: () => void;
}) {
  const { t, call, cycle, format, refresh } = useUI();
  const preview = useData(
    () => call("archive_preview", { reference }),
    [reference, cycle],
  );
  const [busy, wait] = useState(false),
    [receipt, show] = useState<Delivery>(),
    [error, fail] = useState<unknown>();
  async function save() {
    if (!preview.data) return;
    wait(true);
    fail(undefined);
    show(undefined);
    try {
      show(
        await call("archive", {
          reference,
          fingerprint: preview.data.fingerprint,
        }),
      );
      refresh();
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  return (
    <Modal wide title={t("归档研究卡", "Archive research card")} close={close}>
      <div className="stack">
        <Folder />
        {preview.data ? (
          <>
            <PublicBlocks doc={preview.data.document} />
            <details>
              <summary>{t("归档索引", "Card index")} · JSON</summary>
              <pre>{JSON.stringify(preview.data.index, null, 2)}</pre>
              <small>
                {t(
                  "写入时另记归档时间与文件摘要",
                  "Archive time and file digests are added when written",
                )}{" "}
                · {receipt ? format(receipt.at) : "—"}
              </small>
            </details>
            {receipt && <Result receipt={receipt} />}
            {error != null && (
              <p role="alert" className="danger">
                {errorLabel(t, error)}
              </p>
            )}
            <div className="right">
              <button
                className="primary"
                onClick={save}
                disabled={busy || preview.loading}
              >
                <Download />
                {error
                  ? t("重试归档", "Retry archive")
                  : t("保存研究卡", "Save card")}
              </button>
            </div>
          </>
        ) : (
          <Load {...preview} />
        )}
      </div>
    </Modal>
  );
}
function Trace() {
  const { t, call, cycle, refresh, format, openImport } = useUI();
  const [text, filter] = useState(""),
    [pages, move] = useState<string[]>([]);
  const [selected, select] = useState<string[]>([]),
    [confirmed, confirm] = useState(false);
  const [preview, show] = useState<TracePlan>(),
    [receipt, complete] = useState<Delivery>(),
    [error, fail] = useState<unknown>(),
    [busy, wait] = useState(false);
  const entries = useData(
    () =>
      call("events", { query: { q: text, limit: 40, cursor: pages.at(-1) } }),
    [text, cycle, pages.length],
  );
  const reason: Record<string, string> = {
    withdrawn: t("来源已撤回", "Withdrawn"),
    restricted: t("资料受限或包含私人字段", "Restricted or private"),
    unverified: t("尚未核实", "Unverified"),
    expired: t("已过有效期", "Expired"),
    not_yet_valid: t("尚未生效", "Not yet valid"),
    invalid_period: t("有效期有误", "Invalid period"),
    advisory_only: t("纯公告，无单值指标", "Advisory only"),
    missing_source: t("缺少公开来源链接", "Missing public source"),
    unsupported_object: t("不支持的资料类型", "Unsupported object"),
    unsupported_pattern: t("不支持此表达式", "Unsupported pattern"),
    unsafe_value: t("含私有或无法表示的值", "Unsafe value"),
    duplicate: t("重复选择", "Duplicate"),
  };
  function change(next: string[]) {
    select(next);
    confirm(false);
    show(undefined);
    complete(undefined);
    fail(null);
  }
  async function inspect() {
    wait(true);
    fail(null);
    complete(undefined);
    confirm(false);
    try {
      show(await call("trace_preview", { references: selected }));
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  async function save() {
    if (!preview) return;
    wait(true);
    fail(null);
    try {
      complete(
        await call("trace_export", {
          references: selected,
          fingerprint: preview.fingerprint,
          verified: confirmed,
        }),
      );
      refresh();
    } catch (e) {
      if ((e as Failure).code !== "cancelled") fail(e);
    } finally {
      wait(false);
    }
  }
  return (
    <div className="exchange-grid">
      <section className="pane stack">
        <div className="row between wrap">
          <h2>{t("选择证据", "Select evidence")}</h2>
          <button onClick={() => openImport("vendor")}>
            <FileUp />
            {t("导入公告", "Import advisory")}
          </button>
        </div>
        <div className="searchbox">
          <Search />
          <input
            type="search"
            aria-label={t("筛选公告", "Filter advisories")}
            value={text}
            placeholder={t("标题、编号或产品", "Title, ID or product")}
            onChange={(e) => {
              filter(e.target.value);
              move([]);
            }}
          />
        </div>
        {!entries.data ? (
          <Load {...entries} />
        ) : (
          <>
            <div className="row between wrap">
              <button
                className="link"
                disabled={entries.loading || busy}
                onClick={() =>
                  change([
                    ...new Set([
                      ...selected,
                      ...entries.data!.items.map((e) => e.current),
                    ]),
                  ])
                }
              >
                {t("选择本页", "Select page")}
              </button>
              <button className="link" onClick={() => change([])}>
                {t("清空选择", "Clear")}
              </button>
            </div>
            <div className="transfer-list">
              {entries.data.items.map((e) => (
                <label className="check" key={e.current}>
                  <input
                    type="checkbox"
                    disabled={entries.loading || busy}
                    checked={selected.includes(e.current)}
                    onChange={(v) =>
                      change(
                        v.target.checked
                          ? [...selected, e.current]
                          : selected.filter((r) => r !== e.current),
                      )
                    }
                  />
                  <span>
                    {e.title}
                    <small>
                      <span className="ref">{e.id}</span> ·{" "}
                      {format(e.latest, true)}
                    </small>
                  </span>
                </label>
              ))}
              {!entries.data.items.length && (
                <Empty title={t("没有可选记录", "No records")} />
              )}
            </div>
          </>
        )}
        <div className="row between wrap">
          <div className="row">
            <button
              className="icon"
              aria-label={t("上页", "Previous")}
              title={t("上页", "Previous")}
              disabled={!pages.length}
              onClick={() => move(pages.slice(0, -1))}
            >
              <ChevronLeft />
            </button>
            <button
              className="icon"
              aria-label={t("下页", "Next")}
              title={t("下页", "Next")}
              disabled={!entries.data?.next}
              onClick={() => move([...pages, entries.data!.next!])}
            >
              <ChevronRight />
            </button>
          </div>
          <button
            disabled={!selected.length || busy}
            className="primary"
            onClick={inspect}
          >
            {t("预览字段", "Preview fields")} · {selected.length} <ArrowRight />
          </button>
        </div>
      </section>

      <section className="pane stack parcel">
        <div>
          <h2>TraceGraph · STIX 2.1</h2>
          <small>
            {t(
              "仅导出文件名或 SHA-256 单值等式。可见范围不含设备、清单、私人笔记和原始日志。",
              "Single filename or SHA-256 equality only. Excludes inventory, devices, raw logs and notes.",
            )}{" "}
            2,048 · 512 KiB
          </small>
        </div>
        {error != null && (
          <p role="alert" className="danger">
            {errorLabel(t, error)}
          </p>
        )}
        {preview ? (
          <>
            <strong>
              {t("纳入", "Included")} {preview.included} ·{" "}
              {t("跳过", "Skipped")} {preview.skipped} · {preview.bytes} B
            </strong>
            <div className="transfer-list">
              {preview.rows.map((row, i) => {
                const indicator = row.indicator,
                  source = indicator?.external_references[0];
                return (
                  <div className="transfer-row" key={i}>
                    {indicator ? (
                      <>
                        <b>
                          {i + 1}. {source?.external_id} · {source?.source_name}
                        </b>
                        <pre>{indicator.pattern}</pre>
                        <small>
                          {indicator.valid_from} →{" "}
                          {indicator.valid_until ?? "—"}
                        </small>
                        <small>{source?.url}</small>
                      </>
                    ) : (
                      <p>
                        {i + 1}. {reason[row.reason] ?? row.reason}
                      </p>
                    )}
                    <small className="ref">{row.reference}</small>
                  </div>
                );
              })}
            </div>
            <details>
              <summary>
                {t("调查摘要和完整字段", "Summary and all fields")}
              </summary>
              <pre>{preview.summary}</pre>
              {preview.bundle != null && (
                <pre>{JSON.stringify(preview.bundle, null, 2)}</pre>
              )}
            </details>
            {receipt ? (
              <Result receipt={receipt} />
            ) : (
              <>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={confirmed}
                    onChange={(e) => confirm(e.target.checked)}
                  />
                  {t(
                    "我已核对字段，确认获准交接这些公开记录",
                    "I verified the fields and may share these records",
                  )}
                </label>
                <div className="right">
                  <button
                    className="primary"
                    onClick={save}
                    disabled={busy || !confirmed}
                  >
                    <Download />
                    {preview.included
                      ? t("选择目录并导出", "Choose folder and export")
                      : t("仅保存跳过清单", "Save exclusions only")}
                  </button>
                </div>
              </>
            )}
          </>
        ) : (
          <Empty
            title={t(
              "先选择资料，再核对字段",
              "Select records to review fields",
            )}
          >
            <p>
              {t(
                "无法表示或受限的记录会在清单中标出。交接仅生成文件，不会发送到外部服务。",
                "Unsupported or restricted records are listed as exclusions. Files stay local.",
              )}
            </p>
          </Empty>
        )}
      </section>
    </div>
  );
}
export function Exchange() {
  const { t, go, call, cycle, format } = useUI();
  const [tab, select] = useState("TraceGraph");
  const history = useData(() => call("artifacts", {}), [cycle]);
  return (
    <section className="scroll padded">
      <Title
        title={t("文件交接", "Exchange")}
        subtitle={t("仅写入你选择的目录", "Only selected folders are used")}
      >
        <div className="segmented">
          {["TraceGraph", "Aether"].map((k) => (
            <button key={k} aria-pressed={k === tab} onClick={() => select(k)}>
              {k}
            </button>
          ))}
        </div>
      </Title>
      {tab === "TraceGraph" ? (
        <Trace />
      ) : (
        <Group
          title="Aether"
          note={t(
            "在研究中心选择一份允许再分发的版本，核对 PDF 和索引后归档。",
            "Select a shareable paper edition in Research and review the card before saving.",
          )}
        >
          <Folder />
          <div className="row">
            <button className="primary" onClick={() => go("research")}>
              <BookOpen />
              {t("选择研究卡", "Choose a paper")}
            </button>
          </div>
        </Group>
      )}
      <details className="pane transfers">
        <summary>{t("最近交接记录", "Recent transfers")}</summary>
        <ul className="rules">
          {history.data
            ?.filter((a) => ["trace", "aether"].includes(a.kind))
            .map((a) => (
              <li key={a.id}>
                {format(a.at)} · {a.kind} · {a.result}{" "}
                <small className="ref">{a.digest}</small>
              </li>
            ))}
        </ul>
      </details>
    </section>
  );
}
