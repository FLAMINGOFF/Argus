import { useState, useEffect } from "react";
import {
  ArrowRight,
  ChevronRight,
  CloudOff,
  Database,
  Download,
  ExternalLink,
  FileUp,
  Plus,
  RefreshCw,
  Upload,
} from "lucide-react";
import { ModelSettings } from "./Analysis";
import type {
  Failure,
  Health,
  ImportOptions,
  ImportProgress,
  Preferences,
  Preview,
  Source,
} from "./api";
import { LocalData } from "./Recovery";
import { PaperFields, quality } from "./Research";
import { PolicySettings } from "./Review";
import {
  Badge,
  errorLabel,
  Group,
  labels,
  Load,
  Modal,
  Title,
  useData,
  useUI,
} from "./ui";

export function ImportBox({
  initial,
  close,
}: {
  initial: string;
  close: () => void;
}) {
  const { t, call, notify, refresh } = useUI();
  const [opts, set] = useState<ImportOptions>({
    format: initial,
    allow_analysis: false,
    allow_exchange: false,
  });
  const [preview, show] = useState<Preview>(),
    [paste, toggle] = useState(initial === "paper_id"),
    [error, fail] = useState<unknown>(),
    [busy, wait] = useState(false);
  const [attempt, track] = useState<string>();
  const [progress, report] = useState<ImportProgress>();
  const [cancelled, setCancelled] = useState(false);
  useEffect(() => {
    if (!preview || !attempt) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const inspect = async () => {
      try {
        const result = await call("import_status", { preview_id: preview.id });
        if (!stopped) report(result);
      } catch {
        // The main commit response is authoritative, including preview expiry.
      }
      if (!stopped) timer = setTimeout(inspect, 160);
    };
    timer = setTimeout(inspect, 120);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [preview, attempt, call]);
  async function cancel() {
    if (!attempt || !preview) return;
    try {
      const result = await call("cancel_import", {
        preview_id: preview.id,
        attempt,
      });
      if (result.cancelled)
        report((p) => (p ? { ...p, phase: "cancelling" } : undefined));
    } catch (e) {
      fail(e);
    }
  }
  const formats: Record<string, string> = {
    device_csv: t("设备清单 · CSV", "Device inventory · CSV"),
    device_json: t("设备清单 · JSON", "Device inventory · JSON"),
    cyclonedx: "CycloneDX 1.5 / 1.6 · JSON",
    spdx: "SPDX 2.3 · JSON",
    npm_lock: "package-lock.json v2 / v3",
    cargo_lock: "Cargo.lock",
    uv_lock: "uv.lock",
    stream: t("离线事件流 · JSON", "Offline stream · JSON"),
    vendor: t("厂商公告 · JSON", "Vendor advisory · JSON"),
    asd: "ASD · JSON",
    kev: "CISA KEV · JSON",
    epss: "FIRST EPSS · JSON / CSV",
    ghsa: "GitHub Advisory · JSON",
    cve: "CVE · JSON",
    nvd: "NVD · JSON",
    osv: "OSV · JSON",
    osv_zip: t("OSV 分生态离线数据 · ZIP", "OSV ecosystem archive · ZIP"),
    rss: "RSS · XML",
    atom: "Atom · XML",
    arxiv: "arXiv · XML",
    paper_id: t(
      "论文 · DOI / arXiv 编号 / 网址",
      "Paper · DOI / arXiv ID / URL",
    ),
    paper_pdf: t("授权论文 · PDF", "Licensed paper · PDF"),
    bibliography: t("书目 · BibTeX", "Bibliography · BibTeX"),
    paper_json: t("论文元数据 · JSON", "Paper metadata · JSON"),
  };
  const paper =
    opts.format.startsWith("paper_") || opts.format === "bibliography";
  const device = opts.format.startsWith("device_");
  const project = [
    "cyclonedx",
    "spdx",
    "npm_lock",
    "cargo_lock",
    "uv_lock",
  ].includes(opts.format);
  const change = (patch: Partial<ImportOptions>) => {
    if (patch.format) {
      toggle(patch.format === "paper_id");
      patch.input = undefined;
      patch.paper = undefined;
    }
    set({ ...opts, ...patch });
    show(undefined);
    fail(null);
  };
  async function submit() {
    if (busy) return;
    fail(null);
    setCancelled(false);
    wait(true);
    try {
      if (!preview) {
        show(
          await call("import_preview", {
            options: { ...opts, input: paste ? (opts.input ?? "") : undefined },
          }),
        );
        return;
      }
      const id = crypto.randomUUID();
      track(id);
      report(undefined);
      const stats = await call(
        "import_commit",
        {
          preview_id: preview.id,
          hash: preview.hash,
        },
        undefined,
        id,
      );
      notify(
        t(
          "已保存 " +
            stats.added +
            " 份资料、" +
            stats.components +
            " 个组件，跳过 " +
            stats.skipped +
            " 行。",
          "Saved " +
            stats.added +
            " records and " +
            stats.components +
            " components. Skipped " +
            stats.skipped +
            " rows.",
        ),
      );
      refresh();
      close();
    } catch (e) {
      if ((e as Failure).code !== "cancelled") fail(e);
      else if (preview) setCancelled(true);
    } finally {
      track(undefined);
      wait(false);
    }
  }
  return (
    <Modal
      title={
        preview ? t("确认导入", "Confirm import") : t("导入资料", "Import data")
      }
      close={() => {
        if (!busy) close();
      }}
    >
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        {preview ? (
          <>
            <dl className="counts">
              {[
                [
                  paper ? t("论文", "Papers") : t("公告", "Articles"),
                  preview.articles,
                ],
                [t("组件", "Components"), preview.components],
                [t("重复", "Duplicates"), preview.duplicates],
                [t("未知版本", "Unknown"), preview.unknown],
              ].map(([k, v]) => (
                <div key={k}>
                  <dt>{k}</dt>
                  <dd>{v}</dd>
                </div>
              ))}
            </dl>
            <div className="preview-list">
              {preview.sample.articles.map((s, i) => (
                <p key={i}>
                  {s.title}
                  <small>
                    {s.id} {s.product && " · " + s.product}
                    {s.pages != null && " · " + s.pages + t(" 页", " pages")}
                    {s.warnings?.map((w) => (
                      <span className="caution" key={w}>
                        {quality(t, w)}
                      </span>
                    ))}
                  </small>
                </p>
              ))}
              {preview.sample.components.map((s, i) => (
                <p key={i}>
                  {s.product} · {s.version ?? "—"}
                  <small>
                    {s.asset} · {s.platform} · {s.scope}
                  </small>
                </p>
              ))}
            </div>
            {preview.coverage.length > 0 && (
              <small>
                {t("覆盖范围", "Coverage")} ·{" "}
                {preview.coverage.map((c) => labels(t)[c] ?? c).join(", ")}
              </small>
            )}
            <small className="ref break">SHA-256 · {preview.hash}</small>
            {!!preview.issues.length && (
              <div className="notice warn">
                <b>
                  {preview.issues.length} {t("行将隔离", "items to quarantine")}
                </b>
                {preview.issues.slice(0, 5).map((i) => (
                  <p key={i.row}>
                    #{i.row} · {errorLabel(t, i, true)}
                  </p>
                ))}
                <button
                  type="button"
                  onClick={() =>
                    call("export_issues", { issues: preview.issues })
                      .then(() => notify(t("已保存错误行", "Issues saved")))
                      .catch(fail)
                  }
                >
                  <Download />
                  {t("下载错误行", "Save issues")}
                </button>
              </div>
            )}
          </>
        ) : (
          <>
            <label>
              {t("资料格式", "Format")}
              <select
                value={opts.format}
                onChange={(e) =>
                  change({
                    format: e.target.value,
                    mapping: {},
                    scope: undefined,
                    project: undefined,
                    allow_analysis: false,
                    allow_exchange: false,
                  })
                }
              >
                {Object.entries(formats).map(([k, name]) => (
                  <option key={k} value={k}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
            {paper && (
              <PaperFields
                opts={opts}
                update={(patch) =>
                  change({
                    paper: { ...opts.paper, ...patch },
                    ...(patch?.retain_text === false
                      ? { allow_analysis: false }
                      : {}),
                  })
                }
              />
            )}
            {(device || project) && (
              <>
                <div className="columns">
                  {project && (
                    <label>
                      {t("项目代号", "Project ID")}
                      <input
                        required
                        maxLength={128}
                        value={opts.project ?? ""}
                        onChange={(e) => change({ project: e.target.value })}
                      />
                    </label>
                  )}
                  <label>
                    {t("默认适用范围", "Default scope")}
                    <select
                      value={opts.scope ?? (device ? "deployed" : "source")}
                      onChange={(e) => change({ scope: e.target.value })}
                    >
                      {["source", "build", "deployed", "unknown"].map((k) => (
                        <option value={k} key={k}>
                          {labels(t)[k]}
                        </option>
                      ))}
                    </select>
                  </label>
                </div>
                {device && (
                  <details>
                    <summary>
                      {t(
                        "字段映射 · 输入文件中的实际列名",
                        "Field mapping · column names in the file",
                      )}
                    </summary>
                    <div className="map-grid">
                      {[
                        "asset",
                        "product",
                        "platform",
                        "version",
                        "coverage",
                        "collected_at",
                        "ecosystem",
                        "purl",
                        "arch",
                        "distro",
                        "branch",
                        "scope",
                        "conditions",
                        "critical",
                      ].map((k) => (
                        <label key={k}>
                          {k}
                          <input
                            placeholder={k}
                            value={opts.mapping?.[k] ?? ""}
                            onChange={(e) => {
                              const mapping = { ...opts.mapping };
                              if (e.target.value) mapping[k] = e.target.value;
                              else delete mapping[k];
                              change({ mapping });
                            }}
                          />
                        </label>
                      ))}
                    </div>
                  </details>
                )}
                <small>
                  {device
                    ? t(
                        "前六列为基础字段，采集时间含时区，coverage 填 complete、partial 或 unknown。版本未知可留空。",
                        "The first six fields are required. Include the offset in collected_at and set coverage to complete, partial or unknown. Versions may be blank.",
                      )
                    : t(
                        "仅在本地解析。不会运行依赖或项目脚本。",
                        "Parsed locally. Project scripts and packages never run.",
                      )}
                </small>
              </>
            )}
            {!["osv_zip", "paper_pdf"].includes(opts.format) && (
              <div className="segmented">
                {[false, true].map((v) => (
                  <button
                    type="button"
                    key={String(v)}
                    aria-pressed={v === paste}
                    onClick={() => toggle(v)}
                  >
                    {v
                      ? t("粘贴文本", "Paste text")
                      : t("本地文件", "Local file")}
                  </button>
                ))}
              </div>
            )}
            {paste ? (
              <textarea
                className="editor"
                required
                rows={opts.format === "paper_id" ? 2 : 8}
                placeholder={
                  opts.format === "paper_id"
                    ? "DOI · arXiv ID · https://…"
                    : t("粘贴原始内容", "Paste source data")
                }
                value={opts.input ?? ""}
                onChange={(e) => change({ input: e.target.value })}
              />
            ) : (
              <div className="file-prompt">
                <FileUp />
                {t(
                  "下一步将打开系统文件选择器。最大 32 MB。",
                  "Select a file in the next step. Maximum 32 MB.",
                )}
              </div>
            )}
            {!device && !project && (
              <fieldset>
                <legend>
                  {paper
                    ? t("研究资料授权", "Research permissions")
                    : t("公开公告授权", "Public advisory permissions")}
                </legend>
                <label className="check">
                  <input
                    type="checkbox"
                    disabled={paper && !opts.paper?.retain_text}
                    checked={opts.allow_analysis}
                    onChange={(e) =>
                      change({ allow_analysis: e.target.checked })
                    }
                  />
                  {t(
                    "允许将公开原文用于模型分析",
                    "Allow model analysis of public evidence",
                  )}
                </label>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={opts.allow_exchange}
                    onChange={(e) =>
                      change({ allow_exchange: e.target.checked })
                    }
                  />
                  {t(
                    "允许再分发已核实的公开内容",
                    "Allow redistribution of verified public data",
                  )}
                </label>
                <small>
                  {t(
                    "默认仅本机保存。清单和私人笔记始终排除。",
                    "Saved locally by default. Inventory and notes are excluded.",
                  )}
                </small>
              </fieldset>
            )}
          </>
        )}
        {error != null && (
          <p role="alert" className="danger">
            {errorLabel(t, error)}
          </p>
        )}
        {cancelled && (
          <div role="status" className="notice">
            {t(
              "导入已取消，未保存这批资料。可重新确认。",
              "Import cancelled. No changes were saved. You can retry.",
            )}
          </div>
        )}
        {attempt && progress && (
          <section className="stack" role="status">
            <div className="row between">
              <b>
                {progress.phase === "recomputing"
                  ? t("重算受影响的事件", "Recomputing affected events")
                  : progress.phase === "committing"
                    ? t("正在提交", "Committing")
                    : progress.phase === "cancelling"
                      ? t("正在回滚", "Rolling back")
                      : t("核对并写入资料", "Checking and saving records")}
              </b>
              {progress.total > 0 && (
                <small>
                  {progress.completed} / {progress.total}
                </small>
              )}
            </div>
            <progress
              aria-label={t("导入进度", "Import progress")}
              max={progress.total || 1}
              value={progress.total ? progress.completed : undefined}
            />
          </section>
        )}
        <div className="right">
          {attempt && opts.format !== "paper_pdf" && (
            <button
              type="button"
              onClick={cancel}
              disabled={
                !progress ||
                !["writing", "checking", "recomputing"].includes(progress.phase)
              }
            >
              {t("取消导入", "Cancel import")}
            </button>
          )}
          {preview && !busy && (
            <button
              type="button"
              onClick={() => {
                show(undefined);
                fail(null);
              }}
            >
              {t("重新选择", "Choose again")}
            </button>
          )}
          <button
            className="primary"
            disabled={
              busy || (!!preview && preview.articles + preview.components === 0)
            }
          >
            {busy
              ? "…"
              : preview
                ? t("确认保存", "Save import")
                : t("预览导入", "Preview import")}
            <ArrowRight />
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function SourcePage() {
  const {
    cycle,
    call,
    t,
    home,
    go,
    openImport,
    format,
    refresh,
    notify,
    fail,
  } = useUI();
  const sources = useData(() => call("sources", {}), [cycle]);
  const [edit, setEdit] = useState<Source>(),
    [category, cat] = useState(""),
    [syncing, setSync] = useState<{
      source: string;
      id: string;
      stopping: boolean;
    }>();
  function run(h: Health) {
    const id = crypto.randomUUID();
    setSync({ source: h.config.id, id, stopping: false });
    call("sync", { source: h.config.id }, undefined, id)
      .then((s) => {
        if (s.error) fail({ code: s.error });
        else
          notify(
            t("同步完成", "Sync completed") + " · " + (s.stats?.added ?? 0),
          );
      })
      .catch(fail)
      .finally(() => {
        refresh();
        setSync(undefined);
      });
  }
  return (
    <section className="padded scroll">
      <Title
        title={t("数据源", "Data sources")}
        subtitle={t(
          "逐项管理访问、留存、分析和再分发权限。",
          "Control access, retention, analysis and redistribution separately.",
        )}
      >
        <button
          className="primary"
          onClick={() =>
            setEdit({
              id: "",
              name: "",
              category: "research",
              format: "rss",
              url: "",
              license: "",
              mode: "feed",
              estimate: "≤32 MB",
              interval_minutes: 360,
              enabled: true,
              save: true,
              ai: false,
              redistribute: false,
            })
          }
        >
          <Plus />
          {t("添加订阅", "Add feed")}
        </button>
      </Title>
      {!home.preferences.online && (
        <div className="notice row wrap offline">
          <CloudOff />
          {t(
            "当前离线，仍可使用本地文件。",
            "Offline. File imports remain available.",
          )}
          {!home.demo && (
            <button className="link" onClick={() => go("settings")}>
              {t("联网设置", "Network settings")}
              <ChevronRight />
            </button>
          )}
        </div>
      )}
      <div className="chips">
        {["", "government", "open_source", "vendor", "research", "papers"].map(
          (c) => (
            <button
              className={c === category ? "soft" : "quiet"}
              aria-pressed={c === category}
              key={c}
              onClick={() => cat(c)}
            >
              {c ? labels(t)[c] : t("全部", "All")}
            </button>
          ),
        )}
      </div>
      {!sources.data ? (
        <Load {...sources} />
      ) : (
        <div className="sources">
          {sources.data
            .filter((h) => !category || h.config.category === category)
            .map((h) => {
              const c = h.config,
                running = syncing?.source === c.id;
              return (
                <div className="source-row" key={c.id}>
                  <div>
                    <div className="row wrap">
                      <strong>{c.name}</strong>
                      <span className="tag">{labels(t)[c.mode]}</span>
                      {c.enabled && (
                        <span className="tag good">
                          {t("定时获取", "Scheduled")}
                        </span>
                      )}
                    </div>
                    <small>{c.license}</small>
                    {h.error && (
                      <p className="danger">
                        {errorLabel(t, { code: h.error })} ·{" "}
                        {h.job_status === "retry"
                          ? t("下次重试 ", "Next retry ") + format(h.next_due)
                          : t(
                              "查看诊断后手动重试",
                              "Check diagnostics before retrying",
                            )}
                      </p>
                    )}
                  </div>
                  <small>
                    {t("上次成功", "Last success")} · {format(h.last_success)}
                    {h.isolated > 0 && (
                      <span className="caution">
                        {t("隔离", "Quarantined")} {h.isolated}
                      </span>
                    )}
                  </small>
                  <div className="row wrap">
                    {c.mode !== "link" && (
                      <button
                        className="quiet"
                        onClick={() => openImport(c.format)}
                      >
                        <Upload />
                        {t("导入", "Import")}
                      </button>
                    )}
                    {c.enabled && (
                      <button
                        disabled={!home.preferences.online || !!syncing}
                        onClick={() => run(h)}
                      >
                        <RefreshCw className={running ? "spin" : ""} />
                        {running ? t("同步中", "Syncing") : t("同步", "Sync")}
                      </button>
                    )}
                    {running && (
                      <button
                        disabled={syncing.stopping}
                        onClick={() => {
                          call("cancel", { job: syncing.id })
                            .then(({ cancelled }) => {
                              if (cancelled) {
                                setSync((old) =>
                                  old?.id === syncing.id
                                    ? { ...old, stopping: true }
                                    : old,
                                );
                                notify(
                                  t(
                                    "已取消同步，未提交的响应将丢弃。",
                                    "Cancelled. Uncommitted data will be discarded.",
                                  ),
                                );
                              }
                              refresh();
                            })
                            .catch(fail);
                        }}
                      >
                        {syncing.stopping
                          ? t("正在取消", "Cancelling")
                          : t("取消同步", "Cancel sync")}
                      </button>
                    )}
                    {["manual", "link"].includes(c.mode) ? (
                      <button
                        title={c.url}
                        disabled={!home.preferences.online}
                        onClick={() => {
                          if (confirm(c.url))
                            call("open_directory_link", { source: c.id }).catch(
                              fail,
                            );
                        }}
                      >
                        <ExternalLink />
                        {t("官网", "Website")}
                      </button>
                    ) : (
                      <button onClick={() => setEdit(c)}>
                        {t("配置", "Configure")}
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
        </div>
      )}
      {edit && <SourceEdit edit={edit} close={() => setEdit(undefined)} />}
    </section>
  );
}

function SourceEdit({ edit, close }: { edit: Source; close: () => void }) {
  const [s, set] = useState(edit),
    [error, fail] = useState<unknown>();
  const { t, call, refresh, home } = useUI();
  const feed = s.mode === "feed";
  return (
    <Modal title={s.name || t("添加订阅", "Add feed")} close={close}>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          call("configure_source", { config: s })
            .then(() => {
              refresh();
              close();
            })
            .catch(fail);
        }}
      >
        {feed && (
          <>
            <label>
              {t("名称", "Name")}
              <input
                required
                value={s.name}
                onChange={(e) => set({ ...s, name: e.target.value })}
              />
            </label>
            <label>
              {t("格式", "Format")}
              <select
                value={s.format}
                onChange={(e) => set({ ...s, format: e.target.value })}
              >
                <option value="rss">RSS</option>
                <option value="atom">Atom</option>
              </select>
            </label>
            <label>
              {t("许可说明", "Licence")}
              <input
                required
                value={s.license}
                onChange={(e) => set({ ...s, license: e.target.value })}
              />
            </label>
          </>
        )}
        <label>
          {s.mode === "select"
            ? t(
                "官方 URL，请在末尾补全编号",
                "Official URL, append the identifier",
              )
            : "HTTPS URL"}
          <input
            required
            type="url"
            value={s.url}
            readOnly={s.mode !== "select" && (!feed || !!s.id)}
            onChange={(e) => set({ ...s, url: e.target.value })}
          />
        </label>
        <small>
          {s.license && s.license + " · "}
          {t("首次预计", "Estimated first download")} {s.estimate}
        </small>
        <label>
          {t("检查间隔（分钟）", "Interval in minutes")}
          <input
            type="number"
            value={s.interval_minutes}
            min={5}
            max={43200}
            onChange={(e) =>
              set({ ...s, interval_minutes: Number(e.target.value) })
            }
          />
        </label>
        <div>
          {(["enabled", "save", "ai", "redistribute"] as const).map((k, i) => (
            <label className="switch" key={k}>
              <input
                type="checkbox"
                checked={s[k]}
                disabled={home.demo && k === "enabled"}
                onChange={(e) => set({ ...s, [k]: e.target.checked })}
              />
              {
                [
                  t("启用定时获取", "Enable scheduled retrieval"),
                  t("允许保存本地副本", "Store a local copy"),
                  t(
                    "允许模型分析公开资料",
                    "Allow analysis of public evidence",
                  ),
                  t("允许再分发公开材料", "Allow public redistribution"),
                ][i]
              }
            </label>
          ))}
        </div>
        {error != null && (
          <p role="alert" className="danger">
            {errorLabel(t, error)}
          </p>
        )}
        <div className="right">
          <button className="primary" disabled={s.enabled && !s.save}>
            {t("保存", "Save")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
export function Settings() {
  const { home, cycle, call, refresh, t, notify, fail, format } = useUI();
  const jobs = useData(() => call("diagnostics", {}), [cycle]);
  useEffect(() => {
    if (jobs.loading || jobs.error || !home.preferences.online) return;
    const timeout = setTimeout(
      () => jobs.retry(),
      jobs.data?.jobs.some((j) => j.status === "running") ? 1200 : 10000,
    );
    return () => clearTimeout(timeout);
  }, [jobs.loading, jobs.data, jobs.error, home.preferences.online]);
  const states: Record<string, string> = {
    done: t("已完成", "Completed"),
    running: t("同步中", "Running"),
    retry: t("等待重试", "Waiting to retry"),
    failed: t("需要检查", "Failed"),
    cancelled: t("已取消", "Cancelled"),
  };
  const [p, set] = useState<Preferences>(home.preferences),
    [topics, setTopics] = useState(p.topics.join(", "));
  return (
    <section className="padded scroll settings">
      <Title
        title={t("设置与诊断", "Settings")}
        subtitle={"Argus · v7.0.0 · SQLite"}
      />
      <Group
        title={t("工作区偏好", "Preferences")}
        note={t("仅用于这个工作区。", "These apply to this workspace only.")}
      >
        <form
          className="stack"
          onSubmit={(e) => {
            e.preventDefault();
            call("save_preferences", {
              preferences: {
                ...p,
                topics: topics
                  .split(/[,，]/)
                  .map((v) => v.trim())
                  .filter(Boolean),
              },
            })
              .then(() => {
                refresh();
                notify(t("设置已保存", "Settings saved"));
              })
              .catch(fail);
          }}
        >
          <div className="columns">
            <label>
              {t("界面语言", "Language")}
              <select
                value={p.locale}
                onChange={(e) =>
                  set({ ...p, locale: e.target.value as Preferences["locale"] })
                }
              >
                <option value="zh-CN">简体中文</option>
                <option value="en">English</option>
              </select>
            </label>
            <label>
              {t("外观", "Appearance")}
              <select
                value={p.theme}
                onChange={(e) =>
                  set({ ...p, theme: e.target.value as Preferences["theme"] })
                }
              >
                <option value="system">{t("跟随系统", "System")}</option>
                <option value="light">{t("浅色", "Light")}</option>
                <option value="dark">{t("深色", "Dark")}</option>
              </select>
            </label>
            <label>
              {t("工作区时区", "Time zone")}
              <input
                required
                list="zones"
                value={p.timezone}
                onChange={(e) => set({ ...p, timezone: e.target.value })}
              />
              <datalist id="zones">
                {[
                  "Australia/Melbourne",
                  "Asia/Shanghai",
                  "UTC",
                  "America/Los_Angeles",
                  "Europe/London",
                ].map((s) => (
                  <option key={s}>{s}</option>
                ))}
              </datalist>
            </label>
            <label>
              {t("关注主题，用逗号分隔", "Topics, comma separated")}
              <input
                value={topics}
                placeholder="Kubernetes, AWS, Python"
                onChange={(e) => setTopics(e.target.value)}
              />
            </label>
          </div>
          <div>
            {(
              [
                "online",
                "reduced_motion",
                "muted",
                "daily",
                "weekly",
                "monthly",
              ] as const
            ).map((k, i) => (
              <label className="switch" key={k}>
                <input
                  type="checkbox"
                  disabled={home.demo && k === "online"}
                  checked={p[k]}
                  onChange={(e) => set({ ...p, [k]: e.target.checked })}
                />
                {
                  [
                    t(
                      "允许联网（仅已配置的来源和另行授权的服务）",
                      "Network access for configured sources and authorized services",
                    ),
                    t("减少动态效果", "Reduce motion"),
                    t("静音并保留提醒记录", "Mute alerts and keep history"),
                    t("每日简报", "Daily brief"),
                    t("每周研究推荐", "Weekly research review"),
                    t("月度报告", "Monthly trend report"),
                  ][i]
                }
              </label>
            ))}
          </div>
          <div className="row">
            <button className="primary">
              {t("保存偏好", "Save preferences")}
            </button>
          </div>
        </form>
      </Group>
      <PolicySettings />
      <ModelSettings />
      <LocalData />
      <Group
        title={t("同步与诊断", "Sync diagnostics")}
        note={t(
          "来源最近的同步结果，以及未能读取的记录。",
          "Recent source runs and records that could not be read.",
        )}
      >
        {!jobs.data || !!jobs.error ? (
          <Load {...jobs} />
        ) : (
          <>
            <div>
              {jobs.data.jobs.length === 0 && (
                <p className="muted">
                  {t("尚无同步任务。", "No sync jobs yet.")}
                </p>
              )}
              {jobs.data.jobs.map((j) => (
                <div className="job" key={j.id}>
                  <div className="break">
                    <b>{j.source}</b>
                    <small>
                      {t("尝试次数", "Attempts")} {j.attempt} ·{" "}
                      {format(j.at, true)}
                      {j.status === "running" && " · " + j.progress + "%"}
                      {j.status === "retry" &&
                        j.next_run &&
                        " · " +
                          t("下次重试 ", "Next retry ") +
                          format(j.next_run)}
                    </small>
                    {j.status === "running" && (
                      <small>
                        {t("最近进度更新", "Last heartbeat")} ·{" "}
                        {format(j.heartbeat)}
                      </small>
                    )}
                    {j.error && (
                      <small className={j.status === "failed" ? "danger" : ""}>
                        {errorLabel(t, { code: j.error }, true)}
                      </small>
                    )}
                  </div>
                  <Badge state={j.status}>{states[j.status]}</Badge>
                  {["running", "retry"].includes(j.status) ? (
                    <button
                      onClick={() =>
                        call("cancel", { job: j.id }).then(refresh).catch(fail)
                      }
                    >
                      {t("取消", "Cancel")}
                    </button>
                  ) : (
                    j.status === "failed" && (
                      <button
                        disabled={!home.preferences.online}
                        onClick={() =>
                          call("sync", { source: j.source })
                            .then(refresh)
                            .catch(fail)
                        }
                      >
                        {t("重试", "Retry")}
                      </button>
                    )
                  )}
                </div>
              ))}
            </div>
            <h3>{t("隔离记录", "Quarantined rows")}</h3>
            {jobs.data.issues.length ? (
              <ul className="rules">
                {jobs.data.issues.map((r, i) => (
                  <li key={i}>
                    #{r.row} · {errorLabel(t, r, true)}
                  </li>
                ))}
              </ul>
            ) : (
              <p className="muted">
                {t("无隔离条目", "No items in quarantine")}
              </p>
            )}
          </>
        )}
        <div className="row">
          <button
            onClick={() =>
              call("rebuild", {})
                .then((r) => {
                  notify(
                    t("已重建事件索引", "Rebuilt event index") +
                      " · " +
                      r.events,
                  );
                  refresh();
                })
                .catch(fail)
            }
          >
            <Database />
            {t("重建索引", "Rebuild indexes")}
          </button>
        </div>
      </Group>
    </section>
  );
}
