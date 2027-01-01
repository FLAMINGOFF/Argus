import { Metrics } from "./Overview";
import { UseControl } from "./Publication";
import { AnalysisPanel, type CitedExcerpt } from "./Analysis";
import { useState, useEffect, useRef } from "react";
import {
  ArrowRight,
  Upload,
  Globe2,
  ChevronRight,
  ChevronLeft,
  History,
  ListFilter,
  Search,
  Bookmark,
  Check,
  ShieldCheck,
  Clock3,
  CircleHelp,
  RotateCcw,
  ArrowUpDown,
  GitCompareArrows,
  ExternalLink,
  X,
  Layers3,
  FileText,
  Radio,
  ChevronDown,
  Plus,
  CheckCircle2,
} from "lucide-react";
import {
  Badge,
  Empty,
  Load,
  Modal,
  TaskTable,
  Title,
  labels,
  useData,
  useUI,
  platform,
  ruleText,
} from "./ui";
import type { Query, EventRow, Detail, Article, Task } from "./api";

function noun(count: number, singular: string) {
  return count === 1 ? singular : singular + "s";
}

export function Today() {
  const { t, home, go, format, openImport } = useUI();
  const kpis = [
    { label: t("未结事项", "Outstanding"), value: home.open, icon: Clock3 },
    { label: t("重新打开", "Reopened"), value: home.reopened, icon: RotateCcw },
    {
      label: t("待核实", "Needs review"),
      value: home.review,
      icon: CircleHelp,
    },
    { label: t("已验证", "Verified"), value: home.verified, icon: ShieldCheck },
  ];
  return (
    <section className="scroll padded">
      <Title title={t("今日概览", "Today")} subtitle={format(home.now)}>
        <Metrics />
        <button onClick={() => go("sources")}>
          <Globe2 />
          {t("管理来源", "Sources")}
        </button>
        <button className="primary" onClick={() => openImport()}>
          <Upload />
          {t("导入资料", "Import")}
        </button>
      </Title>
      <div className="kpis">
        {kpis.map(({ label, value, icon: Icon }) => (
          <div key={label}>
            <div className="row between">
              {label}
              <Icon />
            </div>
            <strong>{value}</strong>
          </div>
        ))}
      </div>
      <div className="status-line">
        <Clock3 />
        {t("最近成功同步", "Last sync")} ·{" "}
        {home.last_success
          ? format(home.last_success)
          : t("暂无联网采集记录", "No online sync yet")}
        <span>
          {home.events} {t("条事件", noun(home.events, "event"))} ·{" "}
          {home.components} {t("个组件", noun(home.components, "component"))}
        </span>
      </div>
      {!!home.failed_sources && (
        <div className="notice">
          {home.failed_sources}{" "}
          {t(
            "个来源未更新，当前保留最后成功的数据。",
            "sources are stale. Showing their last successful copy.",
          )}
        </div>
      )}
      <div className="pane">
        <div className="row between">
          <h2>{t("需要行动", "Action required")}</h2>
          <button className="link" onClick={() => go("feed")}>
            {t("浏览情报流", "Browse feed")}
            <ArrowRight />
          </button>
        </div>
        {!home.events ? (
          <Empty
            title={t("开始核对第一条公告", "Start with your first advisory")}
          >
            <p>
              {t(
                "导入已保存的公告和清单，或在数据源中授权同步。",
                "Import saved advisories and inventory or enable a source.",
              )}
            </p>
            <button className="primary" onClick={() => openImport()}>
              <Plus />
              {t("导入公告", "Import advisory")}
            </button>
          </Empty>
        ) : home.tasks.some((x) => x.outstanding) ? (
          home.tasks
            .filter((x) => x.outstanding)
            .slice(0, 10)
            .map((x) => (
              <button
                className="list-row"
                key={x.id}
                onClick={() => go("feed", x.event_id)}
              >
                <Badge state={x.state} />
                <span>
                  {x.product} · {platform(x.platform)}
                  <small>
                    {x.event_id} · {x.priority}
                  </small>
                </span>
                <ChevronRight />
              </button>
            ))
        ) : (
          <Empty
            title={t("当前清单没有待办", "No open tasks for this inventory")}
          >
            <p>
              {t(
                "请结合清单覆盖范围与来源新鲜度判断。",
                "Check inventory coverage and source freshness.",
              )}
            </p>
          </Empty>
        )}
      </div>
      {!!home.changes.length && (
        <div className="pane">
          <h2>{t("最近判断", "Recent assessments")}</h2>
          {home.changes.slice(0, 8).map(({ task: r, at }) => (
            <button
              key={r.id + r.row_version}
              className="list-row"
              onClick={() => go("feed", r.event_id, r.updated_at)}
            >
              <History />
              <span>
                {r.product} · {platform(r.platform)}
                <small>
                  {r.event_id} · {format(at)}
                </small>
              </span>
              <Badge state={r.state} />
              <ChevronRight />
            </button>
          ))}
        </div>
      )}
    </section>
  );
}

export function Feed() {
  const {
    call,
    home,
    t,
    go,
    asOf,
    selected,
    cycle,
    openImport,
    refresh,
    fail,
    format,
  } = useUI();
  const [q, setQ] = useState<Query>({}),
    [filters, filter] = useState(false),
    [save, setSave] = useState(false),
    [name, setName] = useState("");
  const [previous, setPrev] = useState<EventRow[]>([]),
    [timeline, expand] = useState(!!asOf),
    [width, resize] = useState(412);
  const container = useRef<HTMLDivElement>(null);
  const results = useData(
    () => call("events", { query: q }, asOf),
    [q, cycle, asOf],
  );
  const sources = useData(
    () => (filters ? call("event_sources", {}, asOf) : Promise.resolve([])),
    [filters, cycle, asOf],
  );
  const items = [...previous, ...(results.data?.items ?? [])];
  const full = Boolean(selected && timeline);
  const update = (value: Query) => {
    setQ({ ...value, cursor: undefined });
    setPrev([]);
  };
  const patch = (value: Query) => update({ ...q, ...value });
  useEffect(() => {
    setPrev((items) => (items.length ? [] : items));
    setQ((v) => (v.cursor ? { ...v, cursor: undefined } : v));
  }, [asOf, cycle]);
  useEffect(() => {
    if (asOf) expand(true);
  }, [asOf]);
  function back() {
    expand(false);
    go("feed");
  }
  return (
    <div
      className={"feed " + (selected ? "selected " : "") + (full ? "full" : "")}
      ref={container}
      style={{ "--detail": width + "px" } as React.CSSProperties}
    >
      <section className="stream scroll" aria-hidden={full} hidden={full}>
        <Title
          title={t("情报流", "Intelligence")}
          subtitle={
            home.last_success
              ? format(home.last_success)
              : t("本地证据库", "Local evidence library")
          }
        >
          {!asOf && (
            <button className="primary" onClick={() => openImport()}>
              <Upload />
              {t("导入", "Import")}
            </button>
          )}
        </Title>
        <div className="row filters">
          <div className="searchbox">
            <Search />
            <input
              value={q.q ?? ""}
              onChange={(e) => patch({ q: e.target.value })}
              placeholder={t(
                "关键词、公告编号或产品",
                "Search by keyword, ID or product",
              )}
            />
          </div>
          <button
            className={filters ? "soft" : ""}
            onClick={() => filter((v) => !v)}
            aria-expanded={filters}
          >
            <ListFilter />
            {t("筛选", "Filters")}
          </button>
          <button
            className="icon"
            title={t("切换时间顺序", "Reverse order")}
            aria-label={t("切换时间顺序", "Reverse order")}
            onClick={() => patch({ oldest: !q.oldest })}
          >
            <ArrowUpDown />
          </button>
        </div>
        {filters && (
          <section className="filter-slab">
            <div className="columns">
              <label>
                {t("来源", "Source")}
                <select
                  value={q.source ?? ""}
                  onChange={(e) => patch({ source: e.target.value })}
                >
                  <option value="">{t("全部来源", "All sources")}</option>
                  {!sources.error &&
                    !sources.loading &&
                    sources.data?.map((c) => (
                      <option key={c.id} value={c.id}>
                        {labels(t)[c.id] ?? c.name}
                      </option>
                    ))}
                </select>
                {sources.error ? <Load {...sources} /> : null}
              </label>
              <label>
                {t("产品", "Product")}
                <input
                  value={q.product ?? ""}
                  onChange={(e) => patch({ product: e.target.value })}
                />
              </label>
              <label>
                {t("发布起日", "Published from")}
                <input
                  type="date"
                  value={q.after?.slice(0, 10) ?? ""}
                  onChange={(e) =>
                    patch({
                      after: e.target.value
                        ? e.target.value + "T00:00:00Z"
                        : undefined,
                    })
                  }
                />
              </label>
              <label>
                {t("早于", "Before")}
                <input
                  type="date"
                  value={q.before?.slice(0, 10) ?? ""}
                  onChange={(e) =>
                    patch({
                      before: e.target.value
                        ? e.target.value + "T00:00:00Z"
                        : undefined,
                    })
                  }
                />
              </label>
            </div>
            <div className="row wrap">
              <span className="muted">UTC</span>
              <button className="quiet" onClick={() => update({})}>
                {t("清空筛选", "Reset")}
              </button>
              {!asOf && (
                <button className="link" onClick={() => setSave(true)}>
                  <Bookmark />
                  {t("保存视图", "Save view")}
                </button>
              )}
            </div>
          </section>
        )}
        <div className="chips">
          {home.preferences.topics.map((s) => (
            <button
              key={s}
              className={q.topic === s ? "soft" : ""}
              onClick={() => patch({ topic: q.topic === s ? "" : s })}
            >
              {s}
            </button>
          ))}
          {home.views.map((v) => (
            <button key={v.name} onClick={() => update(v.query)}>
              <Bookmark />
              {v.name}
            </button>
          ))}
        </div>
        {save && (
          <Modal
            title={t("保存视图", "Save view")}
            close={() => setSave(false)}
          >
            <form
              className="stack"
              onSubmit={(e) => {
                e.preventDefault();
                call("save_view", { name, query: q })
                  .then(() => {
                    refresh();
                    setSave(false);
                  })
                  .catch(fail);
              }}
            >
              <input
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
              <button className="primary">{t("保存", "Save")}</button>
            </form>
          </Modal>
        )}
        {results.error || (results.loading && !results.data) ? (
          <Load {...results} />
        ) : !items.length ? (
          <Empty
            search
            title={t("没有符合条件的公告", "No matching advisories")}
          >
            <button onClick={() => update({})}>{t("清空筛选", "Reset")}</button>
          </Empty>
        ) : (
          <div
            className="event-list"
            onKeyDown={(e) => {
              if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
              e.preventDefault();
              const buttons = Array.from(
                e.currentTarget.querySelectorAll("button"),
              );
              buttons[
                buttons.indexOf(e.target as HTMLButtonElement) +
                  (e.key === "ArrowDown" ? 1 : -1)
              ]?.focus();
            }}
          >
            {items.map((item) => (
              <button
                key={item.id}
                className={
                  "event-row " + (selected === item.id ? "active" : "")
                }
                onClick={() => go("feed", item.id, asOf)}
              >
                <div className="row between">
                  <span className="ref">{item.id}</span>
                  <time>{format(item.latest, true)}</time>
                </div>
                <strong>{item.title}</strong>
                <div className="row wrap">
                  <span>{item.product}</span>
                  {item.withdrawn && <Badge state="withdrawn" />}
                  {item.signals.kev && <span className="priority">KEV</span>}
                  <small>
                    {item.origins} {t("组来源", noun(item.origins, "origin"))} ·{" "}
                    {item.reprints}{" "}
                    {t("篇转载", noun(item.reprints, "reprint"))}
                  </small>
                </div>
              </button>
            ))}
          </div>
        )}
        {results.data?.next && !results.loading && (
          <button
            onClick={() => {
              setPrev(items);
              setQ({ ...q, cursor: results.data?.next ?? undefined });
            }}
          >
            {t("加载更多", "Load more")}
          </button>
        )}
      </section>
      {selected && !full && (
        <div
          role="separator"
          className="resizer"
          tabIndex={0}
          aria-valuenow={width}
          aria-label={t("调整详情宽度", "Resize detail")}
          aria-orientation="vertical"
          onKeyDown={(e) => {
            if (["ArrowLeft", "ArrowRight"].includes(e.key))
              resize(
                Math.max(
                  350,
                  Math.min(width + (e.key === "ArrowLeft" ? 20 : -20), 740),
                ),
              );
          }}
          onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
          onPointerMove={(e) => {
            if (e.currentTarget.hasPointerCapture(e.pointerId))
              resize(
                Math.max(
                  350,
                  Math.min(
                    (container.current?.getBoundingClientRect().right ?? 0) -
                      e.clientX,
                    740,
                  ),
                ),
              );
          }}
        />
      )}
      {selected && (
        <Details
          key={selected}
          id={selected}
          full={full}
          expand={expand}
          back={back}
        />
      )}
    </div>
  );
}
function Details({
  id,
  full,
  expand,
  back,
}: {
  id: string;
  full: boolean;
  expand: (open: boolean) => void;
  back: () => void;
}) {
  const { call, t, cycle, asOf, setTime, format, home, go, notify } = useUI();
  // Only a historical frame needs a separate live response for its timeline.
  const live = useData(
    async () => (asOf ? call("detail", { id }) : undefined),
    [cycle, id, !!asOf],
  );
  const view = useData(
    async () => ({
      asOf,
      detail: await call("detail", { id }, asOf),
    }),
    [id, asOf, cycle],
  );
  useEffect(() => {
    let current = true;
    if ((view.error as { code?: string } | undefined)?.code === "not_found") {
      call("resolve_event", { event_id: id }, asOf)
        .then((target) => {
          if (current && target !== id) {
            notify(t("已转到更正后的事件", "Opened corrected event"));
            go("feed", target, asOf);
          }
        })
        .catch(() => {});
    }
    return () => {
      current = false;
    };
  }, [view.error, id, asOf]);
  // Refreshes for the same frame must preserve drafts and the chosen model.
  // Never display the previous frame while a new historical cutoff is loading.
  const d = view.data?.asOf === asOf ? view.data?.detail : undefined;
  const timeline = full ? (asOf ? live.data : d) : undefined;
  const times = new Map<
    number,
    { at: string; what: string; icon: typeof FileText }
  >();
  const byTime = new Map<number, number>();
  for (const a of timeline?.articles ?? []) {
    if (a.kind === "reprint") {
      const n = Date.parse(a.observed_at);
      byTime.set(n, (byTime.get(n) ?? 0) + 1);
    }
  }
  for (const a of timeline?.articles ?? []) {
    const at = a.observed_at,
      n = Date.parse(at);
    const reprints = byTime.get(n) ?? 0;
    const what =
      a.kind === "reprint"
        ? t(
            "合并 " + reprints + " 篇转载",
            reprints + " " + noun(reprints, "reprint"),
          )
        : a.withdrawn
          ? t("来源撤回", "Withdrawn")
          : a.revision > 1
            ? t("厂商修订", "Vendor revision")
            : a.kind === "advisory"
              ? t("公告发布", "First published")
              : labels(t)[a.kind];
    times.set(n, {
      at,
      what,
      icon:
        a.kind === "reprint"
          ? Layers3
          : a.revision > 1
            ? GitCompareArrows
            : FileText,
    });
  }
  for (const task of timeline?.frame.history ?? []) {
    const n = Date.parse(task.updated_at);
    if (!times.has(n))
      times.set(n, {
        at: task.updated_at,
        what:
          task.state === "verified"
            ? t("升级后复核", "Fix verified")
            : t("清单与判断", "Assessment"),
        icon: CheckCircle2,
      });
  }
  const sequence = Array.from(times.entries()).sort(([a], [b]) => a - b);
  const active = sequence
    .filter(([n]) => !asOf || n <= Date.parse(asOf))
    .at(-1)?.[0];
  useEffect(() => {
    const el = document.querySelector(".timeline-list .active");
    if (el && window.innerWidth < 1024)
      el.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [active, full]);
  const link = (
    <button className="quiet" onClick={back}>
      <ChevronLeft />
      {t("情报流", "Back to feed")}
    </button>
  );
  return (
    <>
      {full && (
        <section className="timeline scroll">
          <div>{link}</div>
          <h2>{t("公告历史", "Timeline")}</h2>
          {asOf && !!live.error && <Load {...live} />}
          <div className="timeline-list">
            {sequence.map(([n, { at, what, icon: Icon }]) => (
              <button
                className={active === n ? "active" : ""}
                key={n}
                onClick={() => setTime(at)}
                aria-current={active === n ? "step" : undefined}
              >
                <span className="marker" />
                <time>{format(at, true)}</time>
                <b>
                  <Icon />
                  {asOf && n > Date.parse(asOf)
                    ? t("后续观测", "Later observation")
                    : what}
                </b>
              </button>
            ))}
          </div>
          <button className="link" onClick={() => setTime(undefined)}>
            <History />
            {t("查看最新判断", "Latest assessment")}
          </button>
          <small>{home.preferences.timezone}</small>
        </section>
      )}
      <section className="detail scroll" key={asOf ?? "latest"}>
        {!full && (
          <div className="row between">
            <button className="link" onClick={() => expand(true)}>
              <History />
              {t("时间回放", "Timeline")}
            </button>
            <button
              className="icon"
              onClick={back}
              aria-label={t("关闭详情", "Close detail")}
            >
              <X />
            </button>
          </div>
        )}
        {full && <div className="phone-only">{link}</div>}
        {!d || view.error ? <Load {...view} /> : <EventPanel d={d} id={id} />}
      </section>
    </>
  );
}
import { SourceReview } from "./Review";
import { CompareFrames } from "./Graph";
import { Network } from "lucide-react";
function EventPanel({ d, id }: { d: Detail; id: string }) {
  const { t, format, call, asOf, go, refresh, fail, home } = useUI();
  const [diff, toggleDiff] = useState(false);
  const [compare, show] = useState(false),
    [note, setNote] = useState(""),
    [open, setOpen] = useState<Article & { passage?: CitedExcerpt }>();
  const event = d.frame.events[0],
    tasks = d.frame.tasks;
  const current = d.articles.find((v) => v.evidence_id === event.current)!;
  const top = tasks[0],
    urgent = tasks.filter((v) => v.applicability === "affected");
  const articles = d.articles.filter((a) => a.kind !== "reprint");
  const conflict = tasks.some((v) => v.applicability === "conflict");
  let headline = event.title;
  if (conflict)
    headline = t(
      "来源存在分歧，请核实版本",
      "Conflicting version requirements",
    );
  else if (urgent.length === 1 && urgent[0].fixed) {
    const hit = urgent[0];
    const review = tasks.filter(
      (r) => r !== hit && r.state === "needs_review",
    ).length;
    const shared = tasks.some((r) => r !== hit && r.platform === hit.platform);
    const target =
      shared || !hit.platform || hit.platform === "unknown"
        ? hit.asset
        : platform(hit.platform);
    headline = t(
      (tasks.length > 1 && !review && !shared ? "仅 " : "") +
        target +
        " 需要升级到 " +
        hit.fixed +
        (review ? "，另有 " + review + " 项待核实" : ""),
      target +
        " needs an update to " +
        hit.fixed +
        (review ? " · " + review + " more to review" : ""),
    );
  } else if (top && tasks.every((r) => !r.outstanding))
    headline = tasks.some((r) => r.state === "verified")
      ? t("已验证修复", "Fix verified")
      : t("当前版本满足公告要求", "Installed versions meet requirements");
  else if (top?.state === "needs_review")
    headline = t("仍需补充证据", "More evidence required");
  const s = event.signals;
  return (
    <>
      <div className="row between event-head">
        <span className="crumb">
          {event.product} {event.product ? " / " : ""} <code>{id}</code>
        </span>
        {event.withdrawn ? (
          <Badge state="withdrawn" />
        ) : (
          top && <Badge state={top.state} />
        )}
      </div>
      <h1>{headline}</h1>
      <div className="meta row wrap">
        <span>
          <Layers3 />
          {event.origins} {t("组独立来源", noun(event.origins, "origin"))}
        </span>
        <span>
          {event.revisions} {t("版公告", noun(event.revisions, "revision"))}
        </span>
        <span>
          {event.reprints} {t("篇转载", noun(event.reprints, "reprint"))}
        </span>
      </div>
      {(s.kev != null || s.cvss != null || s.epss != null) && (
        <div className="notice">
          {s.kev && (
            <p>
              KEV ·{" "}
              {t(
                "已有现实利用记录，不能据此判断本机遭入侵。",
                "Known exploitation does not establish local compromise.",
              )}
            </p>
          )}
          {s.cvss != null && <p>CVSS {s.cvss}</p>}
          {s.epss != null && (
            <p>
              EPSS · {t("30 天概率", "30-day probability")}{" "}
              {(s.epss * 100).toFixed(2)}% · {t("百分位", "Percentile")}{" "}
              {s.percentile == null ? "—" : (s.percentile * 100).toFixed(1)} ·{" "}
              {s.score_date}
            </p>
          )}
        </div>
      )}
      {tasks.length ? (
        <>
          <TaskTable tasks={tasks} />
          <p className="muted small">
            {top.reasons.map((k) => labels(t)[k] ?? k).join(" · ")}
          </p>
        </>
      ) : (
        <div className="notice">
          {t(
            "尚无可确认的本地匹配，请核对清单覆盖范围。",
            "No confirmed local match. Check inventory coverage.",
          )}
        </div>
      )}
      <div className="row between">
        <h3>{t("核对依据", "Evidence")}</h3>
        <button className="link" onClick={() => setOpen(current)}>
          <FileText />
          {t("查看原文", "Read source")}
        </button>
      </div>
      <blockquote>
        <div>
          {labels(t)[current.source] ?? current.source}{" "}
          {current.revision > 0 ? "v" + current.revision : ""} ·{" "}
          {format(current.observed_at, true)} {t("已获取", "observed")}
        </div>
        <p>{current.text || current.title}</p>
      </blockquote>
      <div className="row between wrap">
        {articles.length > 1 && (
          <button className="link" onClick={() => show(true)}>
            <GitCompareArrows />
            {t("对比版本", "Compare revisions")}
          </button>
        )}
        <button className="link" onClick={() => go("graph", id, asOf)}>
          <Network />
          {t("展开图谱", "Open graph")}
        </button>
        <button className="link" onClick={() => toggleDiff(true)}>
          {t("对比时点", "Compare frames")}
        </button>
        <SourceReview detail={d} open={setOpen} />
        {diff && <CompareFrames detail={d} close={() => toggleDiff(false)} />}
        {!!tasks.length && (
          <button className="link" onClick={() => go("tasks", id, asOf)}>
            {t("查看对应任务", "Related tasks")}
            <ArrowRight />
          </button>
        )}
      </div>
      {compare && (
        <Modal
          title={t("版本差异", "Revision comparison")}
          close={() => show(false)}
          wide
        >
          <div className="columns compare">
            {[articles[0], current].map((a, i) => (
              <div key={i}>
                <strong>
                  {a.source} · {a.evidence_id}
                </strong>
                <small>{format(a.observed_at)}</small>
                <p>{a.text}</p>
                {a.rules.map((r, i) => (
                  <p key={i}>{ruleText(r, t)}</p>
                ))}
              </div>
            ))}
          </div>
        </Modal>
      )}
      <section className="detail-section">
        <h3>{t("来源与引用", "Source history")}</h3>
        {[...d.articles].reverse().map((a) => (
          <button
            key={a.evidence_id}
            className="list-row"
            onClick={() => setOpen(a)}
          >
            <FileText />
            <span>
              {labels(t)[a.kind]} · {a.evidence_id}
              <small>
                {format(a.observed_at, true)}
                {a.cites ? " → " + a.cites : ""}
              </small>
            </span>
            <ChevronRight />
          </button>
        ))}
      </section>
      {open && (
        <Modal
          title={t("原始证据", "Source evidence")}
          close={() => setOpen(undefined)}
          wide
        >
          <div className="stack">
            <h3>{open.title}</h3>
            <code>{open.evidence_id}</code>
            <span>
              {t("发布时间", "Published")} · {format(open.published_at)}
            </span>
            <span>
              {t("首次获知", "First observed")} · {format(open.observed_at)}
            </span>
            {open.passage && (
              <small>
                {t("发给模型的证据片段", "Excerpt sent to the model")} ·{" "}
                {open.passage.locator}
              </small>
            )}
            <p className="original">
              {open.passage ? (
                <>
                  <mark>{open.passage.text}</mark>
                  {open.text.slice(open.passage.text.length)}
                </>
              ) : (
                open.text
              )}
            </p>
            {open.rules.map((r, i) => (
              <p key={i}>{ruleText(r, t)}</p>
            ))}
            {!asOf && (
              <UseControl key={open.evidence_id} reference={open.evidence_id} />
            )}
            {open.url && (
              <>
                <small>{open.url}</small>
                <button
                  disabled={!home.preferences.online}
                  onClick={() =>
                    call(
                      "open_source",
                      { reference: open.evidence_id },
                      asOf,
                    ).catch(fail)
                  }
                >
                  <ExternalLink />
                  {t("在浏览器打开", "Open in browser")} · {safeHost(open.url)}
                </button>
              </>
            )}
          </div>
        </Modal>
      )}
      <AnalysisPanel
        id={id}
        articles={d.articles}
        open={(article, passage) => setOpen({ ...article, passage })}
      />
      <section className="detail-section">
        <h3>{t("私人笔记", "Private notes")}</h3>
        {d.notes.map((n) => (
          <p key={n.id} className="original">
            {n.text}
            <small>
              {format(n.at)} · {n.ref}
            </small>
          </p>
        ))}
        {!asOf && (
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              call("note", {
                event_id: id,
                reference: current.evidence_id,
                text: note,
                kind: "note",
              })
                .then(() => {
                  setNote("");
                  refresh();
                })
                .catch(fail);
            }}
          >
            <textarea
              value={note}
              maxLength={8192}
              onChange={(e) => setNote(e.target.value)}
              placeholder={t(
                "只保存在本地，不发送给模型",
                "Stored locally and excluded from model requests",
              )}
            />
            <div className="right">
              <button disabled={!note.trim()}>
                <Check />
                {t("保存笔记", "Save note")}
              </button>
            </div>
          </form>
        )}
      </section>
    </>
  );
}
function safeHost(url: string) {
  try {
    return new URL(url).hostname;
  } catch {
    return "—";
  }
}
