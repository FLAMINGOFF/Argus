import { useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  ChevronRight,
  Download,
  FileDiff,
  GitBranch,
  History,
  ListChecks,
  NotebookPen,
  Plus,
  Search,
  ShieldCheck,
  Upload,
} from "lucide-react";
import {
  type Article,
  type EventRow,
  type PageResult,
  type ComponentRow,
  type Decision,
} from "./api";
import { Empty, Modal, labels, useData, ruleText } from "./ui";
import {
  Busy,
  ErrorText,
  Heading,
  Pill,
  Pages,
  useTeam,
  type TeamTask,
  type List,
} from "./teamApi";
import { TeamImport } from "./TeamImport";
type Events = PageResult & { snapshot_id: string };
type Note = {
  id: string;
  actor: string;
  text: string;
  at: string;
  reference: string;
};
type Detail = { event: EventRow; articles: Article[]; notes: Note[] };
type Diff = {
  fields: { field: string; before: unknown; after: unknown }[];
  tasks: { id: string }[];
};
type Edge = {
  id: string;
  from: { label: string };
  to: { label: string };
  relation: string;
  reference: string;
  status: string;
};
type Graph = { nodes: unknown[]; edges: Edge[]; truncated: boolean };

export function TeamEvents() {
  const { t, cycle, api, canWrite, format, selected } = useTeam();
  const [q, edit] = useState(""),
    [id, select] = useState(selected),
    [upload, show] = useState(false),
    [pages, set] = useState<string[]>([]);
  const cursor = pages.at(-1);
  const data = useData(
    () => api<Events>("events", { query: q, limit: 50, cursor }),
    [q, cursor, cycle],
  );
  const latest = id ?? data.data?.items[0]?.id;
  return (
    <>
      <Heading title={t("团队情报", "Team intelligence")}>
        {canWrite && (
          <button className="primary" onClick={() => show(true)}>
            <Upload />
            {t("导入团队资料", "Import team evidence")}
          </button>
        )}
      </Heading>
      <div className="team-columns">
        <section className="stack team-catalog">
          <div className="searchbox">
            <Search />
            <input
              placeholder={t("搜索本团队的公告", "Search this team")}
              value={q}
              onChange={(e) => {
                edit(e.target.value);
                select(undefined);
                set([]);
              }}
            />
          </div>
          {data.error || !data.data ? (
            <Busy {...data} />
          ) : (
            <>
              <div className="row between wrap">
                <small>
                  {t("覆盖事件", "Coverage")} · {data.data.coverage}
                </small>
                {data.data.stale && (
                  <span className="tag warn">
                    {t("资料待更新", "Stale evidence")}
                  </span>
                )}
              </div>
              {!data.data.items.length && (
                <Empty
                  title={t(
                    "没有符合条件的团队公告",
                    "No team advisories found",
                  )}
                />
              )}
              <div>
                {data.data.items.map((e) => (
                  <button
                    key={e.id}
                    className={"event-row " + (e.id === latest ? "active" : "")}
                    onClick={() => select(e.id)}
                  >
                    <strong>{e.title}</strong>
                    <span>
                      <span className="ref">{e.id}</span>
                      <span>
                        {e.revisions}{" "}
                        {t(
                          "个修订",
                          e.revisions === 1 ? "revision" : "revisions",
                        )}
                      </span>
                    </span>
                    <time>{format(e.latest)}</time>
                  </button>
                ))}
              </div>
              <Pages
                offset={pages.length * 50}
                next={!!data.data.next}
                change={(n) => {
                  select(undefined);
                  set(
                    n < pages.length * 50
                      ? pages.slice(0, -1)
                      : [...pages, data.data!.next!],
                  );
                }}
              />
            </>
          )}
        </section>
        {latest && !data.error && !data.loading ? (
          <TeamDetail key={latest} id={latest} />
        ) : (
          <Empty
            title={t(
              "选择公告查看原始证据和处置依据",
              "Choose an advisory to inspect evidence and decisions",
            )}
          />
        )}
      </div>
      {upload && (
        <TeamImport
          close={() => {
            show(false);
            set([]);
            select(undefined);
            edit("");
          }}
        />
      )}
    </>
  );
}
function TeamDetail({ id }: { id: string }) {
  const { api, t, cycle, format, go, refresh, canWrite } = useTeam();
  const [reference, pick] = useState(""),
    [asOf, at] = useState(""),
    [panel, view] = useState<"diff" | "graph">(),
    [text, edit] = useState(""),
    [error, fail] = useState<unknown>(),
    [saving, wait] = useState(false);
  const data = useData(
    () => api<Detail>("event", { as_of: asOf || undefined }, id),
    [cycle, asOf],
  );
  if (data.error || !data.data || data.loading) return <Busy {...data} />;
  const { event, articles, notes } = data.data;
  const current =
    articles.find((a) => a.evidence_id === (reference || event.current)) ??
    articles.at(-1)!;
  const revisions = articles.filter(
    (a) => a.source === current.source && a.external_id === current.external_id,
  );
  return (
    <article className="stack team-article">
      <div>
        <div className="row">
          <span className="ref">{event.id}</span>
          {event.withdrawn && <Pill value="withdrawn" />}
          {event.signals.kev && <Pill value="kev" />}
        </div>
        <h2>{event.title}</h2>
        <div className="meta">
          <span>
            {event.origins}{" "}
            {t("个独立来源", event.origins === 1 ? "origin" : "origins")}
          </span>
          <span>
            {event.reprints}{" "}
            {t("篇转载", event.reprints === 1 ? "reprint" : "reprints")}
          </span>
        </div>
      </div>
      <div className="tools">
        {!asOf && (
          <button onClick={() => go("tasks", id)}>
            <ListChecks />
            {t("查看任务", "View tasks")}
          </button>
        )}
        <button onClick={() => view("graph")}>
          <GitBranch />
          {t("图谱关系", "Graph relations")}
        </button>
      </div>
      {asOf && (
        <div className="history-banner">
          <History />
          {t("只读回放", "Replay")} · {format(asOf)}
          <button
            onClick={() => {
              at("");
              pick("");
            }}
          >
            {t("返回最新", "Back to latest")}
          </button>
        </div>
      )}
      <label>
        {t("原始资料与版本", "Evidence and revisions")}
        <select
          value={current.evidence_id}
          onChange={(e) => pick(e.target.value)}
        >
          {articles.map((a) => (
            <option key={a.evidence_id} value={a.evidence_id}>
              {a.source} · {a.evidence_id} · {format(a.observed_at)}
            </option>
          ))}
        </select>
      </label>
      <div className="team-paper stack">
        <div className="row between wrap">
          <Pill value={current.kind} />
          <small>
            {t("修订", "Revision")} {current.revision} ·{" "}
            {format(current.observed_at)}
          </small>
        </div>
        <p className="original">{current.text || current.title}</p>
        {current.rules.length > 0 && (
          <ul className="rules">
            {current.rules.map((r, i) => (
              <li key={i}>{ruleText(r, t)}</li>
            ))}
          </ul>
        )}
        {current.url && <small className="original">{current.url}</small>}
        <div className="tools">
          <button onClick={() => at(current.observed_at)}>
            <History />
            {t("回放此时", "Replay at this time")}
          </button>
          {revisions.length > 1 && (
            <button onClick={() => view("diff")}>
              <FileDiff />
              {t("核对差异", "Compare revisions")}
            </button>
          )}
        </div>
      </div>
      <h3>
        {t("团队标注", "Team notes")} · {notes.length}
      </h3>
      {notes.map((n) => (
        <div key={n.id} className="note">
          <p className="original">{n.text}</p>
          <small className="break">
            {n.actor} · {format(n.at)} · {n.reference}
          </small>
        </div>
      ))}
      {canWrite && !asOf && (
        <form
          className="stack"
          onSubmit={(e) => {
            e.preventDefault();
            if (saving) return;
            wait(true);
            fail(null);
            api("notes", { reference: current.evidence_id, text: text.trim() })
              .then(() => {
                edit("");
                refresh();
              })
              .catch(fail)
              .finally(() => wait(false));
          }}
        >
          <label>
            {t("关联证据", "Linked evidence")} · {current.evidence_id}
            <textarea
              value={text}
              rows={2}
              onChange={(e) => edit(e.target.value)}
              placeholder={t("团队成员可见", "Visible to team members")}
            />
          </label>
          <ErrorText error={error} />
          <div className="right">
            <button disabled={!text.trim() || saving}>
              <NotebookPen />
              {t("保存标注", "Save note")}
            </button>
          </div>
        </form>
      )}
      {panel === "diff" && (
        <TeamDiff
          event={id}
          revisions={revisions}
          close={() => view(undefined)}
        />
      )}
      {panel === "graph" && (
        <TeamGraph
          event={id}
          asOf={asOf}
          close={() => view(undefined)}
          select={(value) => {
            pick(value);
            view(undefined);
          }}
        />
      )}
    </article>
  );
}
function TeamDiff({
  event,
  revisions,
  close,
}: {
  event: string;
  revisions: Article[];
  close: () => void;
}) {
  const { t, api } = useTeam();
  const [from, start] = useState(0),
    [to, finish] = useState(revisions.length - 1);
  const data = useData(
    () =>
      api<Diff>(
        "diff",
        {
          from_revision: revisions[from].evidence_id,
          to_revision: revisions[to].evidence_id,
        },
        event,
      ),
    [from, to],
  );
  return (
    <Modal title={t("核对差异", "Compare revisions")} close={close} wide>
      <div className="stack">
        <div className="columns">
          {[from, to].map((v, i) => (
            <label key={i}>
              {i ? t("后版", "To") : t("前版", "From")}
              <select
                value={v}
                onChange={(e) => (i ? finish : start)(Number(e.target.value))}
              >
                {revisions.map((a, j) => (
                  <option key={j} value={j} disabled={i ? j <= from : j >= to}>
                    {a.evidence_id}
                  </option>
                ))}
              </select>
            </label>
          ))}
        </div>
        {data.error || !data.data ? (
          <Busy {...data} />
        ) : (
          <>
            <p>
              {t("受影响任务", "Affected tasks")} · {data.data.tasks.length}
            </p>
            {data.data.fields.map((f) => (
              <div key={f.field}>
                <h3>{f.field}</h3>
                <div className="columns">
                  {[f.before, f.after].map((v, i) => (
                    <pre key={i}>
                      {typeof v === "string" ? v : JSON.stringify(v, null, 2)}
                    </pre>
                  ))}
                </div>
              </div>
            ))}
          </>
        )}
      </div>
    </Modal>
  );
}
function TeamGraph({
  event,
  asOf,
  close,
  select,
}: {
  event: string;
  asOf: string;
  close: () => void;
  select: (r: string) => void;
}) {
  const { t, api } = useTeam();
  const [depth, expand] = useState(1);
  const result = useData(
    () =>
      api<Graph>("graph", {
        seed: event,
        as_of: asOf || undefined,
        depth,
        limit: 120,
      }),
    [depth],
  );
  return (
    <Modal
      title={t("图谱关系", "Graph relations") + " · " + event}
      close={close}
      wide
    >
      <div className="stack">
        <div className="segmented">
          {[1, 2, 3].map((n) => (
            <button
              key={n}
              aria-pressed={depth === n}
              onClick={() => expand(n)}
            >
              {n} {t("跳", "hops")}
            </button>
          ))}
        </div>
        {!result.data || result.error ? (
          <Busy {...result} />
        ) : (
          <>
            <small>
              {result.data.nodes.length} {t("节点", "nodes")} ·{" "}
              {result.data.edges.length} {t("条关系", "edges")}
              {result.data.truncated && t(" · 已达上限", " · Limit reached")}
            </small>
            <div>
              {result.data.edges.map((e) => (
                <button
                  key={e.id}
                  className="list-row"
                  onClick={() => select(e.reference)}
                >
                  <span>
                    {e.from.label} → {e.to.label}
                    <small>
                      {e.relation} · {e.reference}
                    </small>
                  </span>
                  <Pill value={e.status} />
                </button>
              ))}
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}

type TaskDetails = {
  task: TeamTask;
  decisions: (Decision & { state: string })[];
  inventory: ComponentRow;
};
export function TeamTasks() {
  const { api, t, cycle, selected, go } = useTeam();
  const [offset, change] = useState(0),
    [opened, show] = useState<string>();
  const data = useData(
    () => api<List<TeamTask>>("tasks", { q: selected, offset, limit: 50 }),
    [offset, cycle, selected],
  );
  return (
    <>
      <Heading title={t("任务复核", "Task review")}>
        {selected && (
          <button onClick={() => go("tasks")}>
            <ArrowLeft />
            {t("全部任务", "All tasks")} · {selected}
          </button>
        )}
      </Heading>
      <div className="pane stack">
        <div className="notice">
          {t(
            "提交处置后，需有满足修复条件的清单和另一位复核员的确认。资料变化时请重新核对版本。",
            "Closure requires a matching inventory and approval by a different reviewer. Recheck versions when evidence changes.",
          )}
        </div>
        {!data.data || data.error ? (
          <Busy {...data} />
        ) : (
          <>
            {!data.data.items.length && (
              <Empty title={t("暂无对应任务", "No matching tasks")} />
            )}
            <div>
              {data.data.items.map((task) => (
                <button
                  className="list-row due"
                  key={task.id}
                  onClick={() => show(task.id)}
                >
                  <Pill value={task.priority} />
                  <span>
                    {task.product} · {task.asset}{" "}
                    <small>
                      <span className="ref">{task.event_id}</span> ·{" "}
                      {task.platform}
                    </small>
                    {task.review_blocked && (
                      <small className="danger">
                        {t("尚无其他复核员", "No independent reviewer")}
                      </small>
                    )}
                  </span>
                  <span className="upgrade">
                    <code>{task.installed ?? "?"}</code>
                    <ArrowRight />
                    <code>{task.fixed ?? "?"}</code>
                  </span>
                  <Pill value={task.state} />
                  <ChevronRight />
                </button>
              ))}
            </div>
            <Pages offset={offset} next={!!data.data.more} change={change} />
          </>
        )}
      </div>
      {opened && (
        <ReviewTask key={opened} id={opened} close={() => show(undefined)} />
      )}
    </>
  );
}
function ReviewTask({ id, close }: { id: string; close: () => void }) {
  const { api, t, cycle, who, space, canWrite, refresh, notify, format, go } =
    useTeam();
  const details = useData(() => api<TaskDetails>("task", {}, id), [cycle]);
  const [note, edit] = useState(""),
    [action, pick] = useState(""),
    [busy, wait] = useState(false),
    [error, fail] = useState<unknown>(),
    [until, schedule] = useState(""),
    [use, choose] = useState("");
  const d = details.data,
    task = d?.task;
  const pending = task?.state === "pending_verification",
    own = task?.submitted_by === who.subject;
  const reviewer = space.role === "reviewer" && !own;
  const options = [
    [
      "approve",
      t("确认修复", "Approve fix"),
      pending && reviewer && task?.review_ready,
    ],
    ["reject", t("退回处理", "Return for work"), pending && reviewer],
    [
      "claim",
      t("接手任务", "Claim task"),
      ["open", "reopened", "deferred", "in_progress", "needs_review"].includes(
        task?.state ?? "",
      ),
    ],
    [
      "submit",
      t("提交验证", "Submit for verification"),
      task?.state === "in_progress",
    ],
    [
      "defer",
      t("暂缓并设截止时间", "Defer until a deadline"),
      !!task?.outstanding && !pending,
    ],
    [
      "reopen",
      t("重新打开", "Reopen"),
      ["verified", "unaffected", "deferred"].includes(task?.state ?? ""),
    ],
    [
      "review",
      t("选择适用证据", "Select applicable evidence"),
      reviewer &&
        !pending &&
        !task?.review_ready &&
        task?.state === "needs_review",
    ],
    [
      "correct",
      t("追加更正", "Append correction"),
      !pending && !task?.review_ready,
    ],
  ] as const;
  const actions = options.filter((row) => row[2]);
  const active = actions.find(([a]) => a === action)?.[0] ?? actions[0]?.[0];
  const date = active === "defer" || active === "review";
  const verify = async () => {
    if (!task || busy || !active) return;
    wait(true);
    fail(null);
    const data = {
      expected_version: task.row_version,
      action: active,
      reason: note.trim(),
      evidence_refs: task.evidence_refs,
      until: date ? until.trim() : undefined,
      selected_ref: active === "review" ? use || task.advisory_ref : undefined,
    };
    try {
      await api("transition", data, id);
      notify(t("团队决定已记录", "Team decision recorded"));
      edit("");
      pick("");
      refresh();
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  };
  return (
    <Modal
      title={t("复核依据", "Review evidence")}
      close={() => !busy && close()}
      wide
    >
      {details.error || !d || !task || details.loading ? (
        <Busy {...details} />
      ) : (
        <div className="stack">
          <div className="row between wrap">
            <h3 className="original">
              {task.product} · {task.platform}
            </h3>
            <Pill value={task.state} />
          </div>
          <div className="team-paper stack">
            <div className="row between wrap">
              <dl className="figures">
                <div>
                  <dt>{t("已安装", "Installed")}</dt>
                  <dd>
                    <code>{task.installed ?? "?"}</code>
                  </dd>
                </div>
                <div>
                  <dt>{t("修复版本", "Fixed")}</dt>
                  <dd>
                    <code>{task.fixed ?? "?"}</code>
                  </dd>
                </div>
              </dl>
              <Pill value={task.applicability} />
            </div>
            <p className="break">
              {task.asset} · {task.inventory_ref} ·{" "}
              {format(d.inventory.collected_at)}
            </p>
            <small>
              {task.reasons.map((r) => labels(t)[r] ?? r).join(" · ")}
            </small>
            <button
              className="link"
              onClick={() => go("events", task.event_id)}
            >
              {t("核对公告", "Read advisory")} · {task.advisory_ref}
              <ChevronRight />
            </button>
            <small className="break">
              {t("引用", "References")} · {task.evidence_refs.join(", ")}
            </small>
          </div>
          <div className="meta">
            <span>v{task.row_version}</span>
            <span>
              {t("负责人", "Owner")} · {task.owner || "—"}
            </span>
            {task.submitted_by && (
              <span>
                {t("提交人", "Submitted by")} · {task.submitted_by}
              </span>
            )}
            {task.reviewed_by && (
              <span>
                {t("复核人", "Reviewed by")} · {task.reviewed_by}
              </span>
            )}
          </div>
          {pending && (
            <div className="notice">
              {task.review_blocked
                ? t(
                    "没有其他复核员。请由管理员另行授权。",
                    "No other reviewer is available. Ask an admin to assign one.",
                  )
                : own
                  ? t(
                      "不能批准本人提交的结论。",
                      "You cannot approve your own submission.",
                    )
                  : task.review_ready
                    ? t(
                        "新清单满足修复要求，请独立复核。",
                        "The new inventory meets the fix requirement. Verify it independently.",
                      )
                    : t(
                        "尚缺满足修复要求的新清单。",
                        "A matching new inventory is still required.",
                      )}
            </div>
          )}
          {canWrite && actions.length > 0 && (
            <form
              className="stack decision-form"
              onSubmit={(e) => {
                e.preventDefault();
                void verify();
              }}
            >
              <label>
                {t("操作", "Action")}
                <select value={active} onChange={(e) => pick(e.target.value)}>
                  {actions.map(([a, label]) => (
                    <option key={a} value={a}>
                      {label}
                    </option>
                  ))}
                </select>
              </label>
              {date && (
                <label>
                  {t("截止时间和时区", "Deadline with offset")}
                  <input
                    required
                    placeholder="2027-04-02T08:00:00+11:00"
                    value={until}
                    onChange={(e) => schedule(e.target.value)}
                  />
                </label>
              )}
              {active === "review" && (
                <label>
                  {t("适用证据", "Applicable evidence")}
                  <select
                    value={use || task.advisory_ref}
                    onChange={(e) => choose(e.target.value)}
                  >
                    {task.evidence_refs
                      .filter((ref) => ref !== task.inventory_ref)
                      .map((ref) => (
                        <option key={ref}>{ref}</option>
                      ))}
                  </select>
                </label>
              )}
              <label>
                {t("判断依据和处置理由", "Evidence and rationale")}
                <textarea
                  required
                  rows={2}
                  value={note}
                  onChange={(e) => edit(e.target.value)}
                />
              </label>
              <ErrorText error={error} />
              <div className="row between wrap">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    fail(null);
                    details.retry();
                  }}
                >
                  {t("重新加载最新版本", "Load latest version")}
                </button>
                <button className="primary" disabled={busy || !note.trim()}>
                  <ShieldCheck />
                  {t("记录决定", "Record decision")}
                </button>
              </div>
            </form>
          )}
          <h3>{t("决定记录", "Decision history")}</h3>
          {!d.decisions.length && (
            <p className="muted">{t("还没有决定。", "No decisions yet.")}</p>
          )}
          {d.decisions.map((item) => (
            <div key={item.request_id} className="team-paper">
              <small>
                {format(item.at)} · {item.actor} · {item.action}
              </small>
              <p className="original">{item.reason}</p>
              <small className="break">{item.evidence_refs.join(", ")}</small>
            </div>
          ))}
        </div>
      )}
    </Modal>
  );
}

type Report = {
  stale: boolean;
  id: string;
  revision: number;
  period: string;
  at: string;
  events: number;
  kev: number;
  sources: number;
  excluded: number;
  title: string;
  formats: string[];
  references?: string[];
};
export function TeamReports() {
  const { t, api, cycle, format, space, canWrite, refresh, notify } = useTeam();
  const [offset, change] = useState(0),
    [kind, choose] = useState("summary"),
    [period, edit] = useState(new Date().toISOString().slice(0, 10)),
    [error, fail] = useState<unknown>(),
    [busy, wait] = useState(false),
    [detail, show] = useState<Report>();
  const list = useData(
    () => api<List<Report>>("reports", { offset, limit: 50 }),
    [offset, cycle],
  );
  async function issue() {
    if (busy) return;
    wait(true);
    fail(null);
    try {
      const snap = await api<Events>("events", { limit: 1 });
      await api("make_report", {
        snapshot_id: snap.snapshot_id,
        kind,
        period:
          kind === "summary"
            ? "all"
            : kind === "monthly"
              ? period.slice(0, 7)
              : period,
        locale: t("zh-CN", "en"),
      });
      change(0);
      refresh();
      notify(t("简报已就绪", "Report ready"));
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  async function save(id: string) {
    wait(true);
    fail(null);
    try {
      const result = await api<{ digest: string; bytes: number }>(
        "export",
        {},
        id,
      );
      notify(
        t("已导出脱敏统计", "Aggregate saved") +
          " · SHA-256 " +
          result.digest.slice(0, 16),
      );
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  return (
    <>
      <Heading
        title={t("脱敏简报", "Aggregate reports")}
        subtitle={t(
          "按 UTC 统计获准事件。导出文件不含成员、设备、标注和原文。",
          "UTC windows for eligible events. Exports exclude people, devices, notes and source text.",
        )}
      />
      {canWrite && (
        <form
          className="columns generator"
          onSubmit={(e) => {
            e.preventDefault();
            void issue();
          }}
        >
          <label>
            {t("统计窗口", "Window")}
            <select value={kind} onChange={(e) => choose(e.target.value)}>
              {["summary", "daily", "weekly", "monthly"].map((v, i) => (
                <option key={v} value={v}>
                  {
                    [
                      t("全部时间", "All time"),
                      t("当日", "Day"),
                      t("从所选日期起七天", "Seven days from date"),
                      t("所在自然月", "Calendar month"),
                    ][i]
                  }
                </option>
              ))}
            </select>
          </label>
          {kind !== "summary" && (
            <label>
              {t("统计日期", "Start date")}
              <input
                type="date"
                required
                value={period}
                onChange={(e) => edit(e.target.value)}
              />
            </label>
          )}
          <button className="primary" disabled={busy}>
            <Plus />
            {t("生成脱敏简报", "Generate report")}
          </button>
        </form>
      )}
      <ErrorText error={error} />
      {!list.data || list.error ? (
        <Busy {...list} />
      ) : (
        <>
          {!list.data.items.length && (
            <Empty title={t("暂无团队简报", "No team reports yet")} />
          )}
          {list.data.items.map((r) => (
            <article className="stack team-report" key={r.id}>
              <div className="row between wrap">
                <div>
                  <h2>{r.title}</h2>
                  <small>
                    {r.period === "all" ? t("全部时间", "All time") : r.period}{" "}
                    · v{r.revision} · {format(r.at)}
                  </small>
                </div>
                {r.stale && (
                  <span className="tag warn">
                    {t("已有更新", "Superseded")}
                  </span>
                )}
              </div>
              <dl className="health-grid">
                {[
                  [t("获准事件", "Eligible events"), r.events],
                  ["KEV", r.kev],
                  [t("证据引用", "References"), r.sources],
                  [t("排除事件", "Excluded"), r.excluded],
                ].map(([k, v]) => (
                  <div key={k}>
                    <dt>{k}</dt>
                    <dd>{v}</dd>
                  </div>
                ))}
              </dl>
              <div className="tools">
                <button
                  onClick={() =>
                    api<Report>("report", {}, r.id).then(show).catch(fail)
                  }
                >
                  {t("查看引用", "View references")}
                </button>
                {space.can_export && (
                  <button
                    disabled={
                      busy ||
                      r.stale ||
                      list.loading ||
                      !r.formats.includes("md")
                    }
                    onClick={() => void save(r.id)}
                  >
                    <Download />
                    {t("导出脱敏报告", "Export aggregate")}
                  </button>
                )}
              </div>
            </article>
          ))}
          <Pages offset={offset} change={change} next={!!list.data.more} />
        </>
      )}
      {detail && (
        <Modal title={detail.title} close={() => show(undefined)}>
          <div className="stack">
            {detail.references?.length
              ? detail.references.map((id) => <Reference key={id} id={id} />)
              : t("没有可用引用", "No eligible references")}
          </div>
        </Modal>
      )}
    </>
  );
}
function Reference({ id }: { id: string }) {
  const { api, go } = useTeam();
  const [data, set] = useState<Article>(),
    [error, fail] = useState<unknown>();
  return (
    <div>
      <button
        className="link"
        onClick={() => api<Article>("evidence", {}, id).then(set).catch(fail)}
      >
        {id}
        <ChevronRight />
      </button>
      <ErrorText error={error} />
      {data && (
        <blockquote>
          <div>
            <b>{data.title}</b>
          </div>
          <p>{data.text}</p>
          <button className="link" onClick={() => go("events", data.event_id)}>
            {data.event_id}
            <ChevronRight />
          </button>
        </blockquote>
      )}
    </div>
  );
}
