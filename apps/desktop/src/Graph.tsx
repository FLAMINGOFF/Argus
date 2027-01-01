import { useState, useMemo, type KeyboardEvent } from "react";
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  Network,
  Table2,
  Clock3,
  FilePlus2,
  History,
  GitCompareArrows,
  ChevronRight,
  FileText,
} from "lucide-react";
import {
  useUI,
  Title,
  Modal,
  labels,
  Load,
  Empty,
  Badge,
  useData,
  errorLabel,
  type T,
} from "./ui";
import type { Article, Detail, EventRow, Task } from "./api";
import { useReportIndex, type Report } from "./Reports";

type GraphNode = { id: string; kind: string; label: string; key: string };
type Edge = {
  id: string;
  from: GraphNode;
  to: GraphNode;
  relation: string;
  status: string;
  reference: string;
  observed_at: string;
  valid_from?: string;
  valid_until?: string;
  event_id: string;
  input_refs: string[];
  rule_version?: string;
  asset?: string;
  scope: string;
};
type GraphData = {
  nodes: GraphNode[];
  edges: Edge[];
  focus: string;
  next?: string;
  truncated?: string;
  duplicate_nodes: number;
  as_of: string;
};
type GraphQuery = {
  event_id: string;
  focus: string;
  asset: string;
  compact: boolean;
  current_rules: boolean;
  cursor?: string;
};
type Interval = {
  event_id: string;
  from: string;
  to: string;
  current_rules: boolean;
};
type Difference = {
  reference_only: number;
  from: string;
  to: string;
  before?: EventRow;
  after?: EventRow;
  added: string[];
  withdrawn: string[];
  moved: string[];
  changes: { field: string; before: unknown; after: unknown }[];
  tasks: { before?: Task; after?: Task }[];
  sources: Report["body"]["sources"];
};
declare module "./api" {
  interface Commands {
    graph: [{ query: GraphQuery }, GraphData];
    compare: [{ span: Interval }, Difference];
    add_difference: [{ span: Interval; report_id: string }, Report];
  }
}
function words(t: T): Record<string, string> {
  return {
    ...labels(t),
    event: t("事件", "Event"),
    revision: t("资料修订", "Revision"),
    vulnerability: t("漏洞标识", "Identifier"),
    component: t("组件", "Component"),
    version: t("版本", "Version"),
    asset: t("资产", "Asset"),
    fix: t("修复说明", "Fix"),
    task: t("任务", "Task"),
    report: t("简报", "Report"),
    cites: t("引用", "Cites"),
    supersedes: t("取代", "Supersedes"),
    alias: t("明确别名", "Alias"),
    mentions: t("相关候选", "Mentions"),
    involves: t("涉及组件", "Involves"),
    installed_on: t("安装于", "Installed on"),
    applies_to: t("确认受影响", "Affects"),
    fixes: t("修复", "Fixes"),
    supports: t("支持", "Supports"),
    contradicts: t("反驳", "Contradicts"),
    derived_from: t("源自", "Derived from"),
    has_version: t("使用版本", "Has version"),
    uses: t("依赖", "Uses"),
    tracks: t("跟踪", "Tracks"),
    concerns: t("对应资产", "Concerns"),
    current: t("当前修订", "Revision"),
    product: t("产品", "Product"),
    rules: t("影响条件", "Affected ranges"),
    signals: t("风险信号", "Signals"),
    lineages: t("独立来源", "Independent sources"),
    reprints: t("转载", "Reprints"),
    policy: t("判断策略", "Policy"),
  };
}
const shorten = (v: string, n = 18) =>
  Array.from(v).length > n
    ? Array.from(v)
        .slice(0, n - 1)
        .join("") + "…"
    : v;
const valid = (s: string) =>
  !isNaN(Date.parse(s)) && /(Z|[+-]\d\d:\d\d)$/.test(s);
function interactive(run: () => void, label: string) {
  return {
    tabIndex: 0,
    role: "button",
    "aria-label": label,
    onClick: run,
    onKeyDown: (e: KeyboardEvent) => {
      if (["Enter", " "].includes(e.key)) {
        e.preventDefault();
        run();
      }
    },
  };
}
type Display = {
  graph: GraphData;
  focus: (n: GraphNode) => void;
  inspect: (e: Edge) => void;
};
function Diagram({ graph: g, focus, inspect }: Display) {
  const { t } = useUI(),
    names = words(t);
  const groups = useMemo(() => {
    const by = new Map<string, Edge[]>();
    for (const e of g.edges) {
      const other = e.from.id === g.focus ? e.to : e.from;
      const list = by.get(other.id) ?? [];
      list.push(e);
      by.set(other.id, list);
    }
    return g.nodes
      .filter((n) => n.id !== g.focus)
      .sort(
        (a, b) =>
          a.kind.localeCompare(b.kind) || a.label.localeCompare(b.label),
      )
      .map((node, i) => ({
        node,
        edges: by
          .get(node.id)!
          .sort(
            (a, b) =>
              Number(["withdrawn", "superseded"].includes(a.status)) -
                Number(["withdrawn", "superseded"].includes(b.status)) ||
              Date.parse(b.observed_at) - Date.parse(a.observed_at),
          ),
        left: i % 2 === 0,
      }));
  }, [g]);
  const center = g.nodes.find((n) => n.id === g.focus)!;
  const height = Math.max(300, Math.ceil(groups.length / 2) * 84 + 32);
  const cx = 480,
    cy = height / 2;
  const box = (n: GraphNode, x: number, y: number, hub = false) => (
    <g
      transform={"translate(" + x + "," + y + ")"}
      className={hub ? "graph-hub" : "graph-node"}
      {...(hub
        ? {}
        : interactive(() => focus(n), t("展开 ", "Expand ") + n.label))}
    >
      <title>{n.label}</title>
      <rect x="-97" y="-29" width="194" height="58" rx="10" />
      <text y="-7">{names[n.kind] ?? n.kind}</text>
      <text y="14" fontWeight="650">
        {shorten(n.label, /[^\u0000-\u00ff]/.test(n.label) ? 12 : 21)}
      </text>
    </g>
  );
  return (
    <div className="diagram">
      <svg
        viewBox={"0 0 960 " + height}
        role="group"
        aria-label={t("可交互关系图", "Interactive graph")}
        style={{ maxHeight: height * 1.35 }}
      >
        <defs>
          {["verified", "uncertain", "retired"].map((k) => (
            <marker
              key={k}
              id={"arr-" + k}
              viewBox="0 0 10 10"
              refX="9"
              refY="5"
              markerWidth="6"
              markerHeight="6"
              orient="auto-start-reverse"
            >
              <path d="M0 0L10 5L0 10Z" className={"arr " + k} />
            </marker>
          ))}
        </defs>
        {groups.map(({ node, edges, left }, i) => {
          const x = left ? 116 : 844,
            y =
              ((Math.floor(i / 2) + 0.5) * (height - 32)) /
                Math.ceil(groups.length / 2) +
              16;
          const edge = edges[0],
            forward = edge.from.id === center.id;
          const style = ["withdrawn", "superseded"].includes(edge.status)
            ? "retired"
            : edge.status === "confirmed"
              ? "verified"
              : "uncertain";
          const dir = left ? -1 : 1,
            end = x - dir * 100,
            begin = cx + dir * 101,
            mid = cx + dir * 182;
          const path =
            "M" +
            begin +
            " " +
            cy +
            " C" +
            mid +
            " " +
            cy +
            " " +
            (cx + dir * 110) +
            " " +
            y +
            " " +
            end +
            " " +
            y;
          const short =
            names[edge.relation] +
            (edges.length > 1 ? " +" + (edges.length - 1) : "");
          return (
            <g key={node.id}>
              <g
                className={"graph-edge " + style}
                {...interactive(
                  () => inspect(edge),
                  edge.from.label +
                    " " +
                    names[edge.relation] +
                    " " +
                    edge.to.label,
                )}
              >
                <title>{short + " · " + names[edge.status]}</title>
                <path
                  d={path}
                  className="connector"
                  markerEnd={forward ? "url(#arr-" + style + ")" : undefined}
                  markerStart={!forward ? "url(#arr-" + style + ")" : undefined}
                />
                <path d={path} className="touch-line" />
                <g transform={"translate(" + mid + "," + y + ")"}>
                  <rect x="-59" y="-19" width="118" height="38" rx="6" />
                  <text y="-2">{(forward === left ? "← " : "→ ") + short}</text>
                  <text y="13" className="legend-text">
                    {names[edge.status]}
                  </text>
                </g>
              </g>
              {box(node, x, y)}
            </g>
          );
        })}
        {box(center, cx, cy, true)}
      </svg>
    </div>
  );
}
function EdgeTable({ graph, focus, inspect }: Display) {
  const { t, format } = useUI(),
    names = words(t);
  const node = (n: GraphNode) =>
    n.id === graph.focus ? (
      <b>{n.label}</b>
    ) : (
      <button className="link" onClick={() => focus(n)}>
        {n.label}
        <ChevronRight />
      </button>
    );
  return (
    <div className="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t("起点", "From")}</th>
            <th>{t("关系与依据", "Evidence")}</th>
            <th>{t("终点", "To")}</th>
            <th>{t("状态", "Status")}</th>
            <th>{t("获知", "Observed")}</th>
          </tr>
        </thead>
        <tbody>
          {graph.edges.map((e) => (
            <tr key={e.id}>
              <td>
                {node(e.from)}
                <small>{names[e.from.kind]}</small>
              </td>
              <td>
                <button className="link" onClick={() => inspect(e)}>
                  {names[e.relation]}
                  <ArrowRight />
                </button>
                <small>{e.reference}</small>
              </td>
              <td>
                {node(e.to)}
                <small>{names[e.to.kind]}</small>
              </td>
              <td>
                <Badge state={e.status} />
              </td>
              <td>{format(e.observed_at)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
function EdgeDetail({
  edge,
  detail,
  close,
  graph,
  inspect,
  focus,
}: { edge: Edge; detail: Detail; close: () => void } & Display) {
  const { t, go, asOf, format } = useUI(),
    names = words(t);
  const s = detail.articles.find((a) => a.evidence_id === edge.reference);
  const c = detail.components.find(
    (c) =>
      c.snapshot === edge.reference && (!edge.asset || c.asset === edge.asset),
  );
  const related = graph.edges.filter(
    (v) =>
      v.id !== edge.id &&
      [v.from.id, v.to.id].includes(edge.from.id) &&
      [v.from.id, v.to.id].includes(edge.to.id),
  );
  return (
    <Modal title={t("关系依据", "Relationship evidence")} close={close} wide>
      <div className="row wrap">
        {[edge.from, edge.to].map((n, i) => (
          <span className="row wrap" key={n.id}>
            {i === 1 && <b>{names[edge.relation]} →</b>}
            <button
              disabled={n.id === graph.focus}
              onClick={() => {
                focus(n);
                close();
              }}
            >
              {n.label}
            </button>
          </span>
        ))}
        <Badge state={edge.status} />
      </div>
      <dl className="facts">
        {[
          [t("获知时间", "Observed"), format(edge.observed_at)],
          [
            t("有效起点（含）", "Valid from, inclusive"),
            edge.valid_from ? format(edge.valid_from) : names.unknown,
          ],
          [
            t("有效终点（不含）", "Valid until, exclusive"),
            edge.valid_until
              ? format(edge.valid_until)
              : t("未注明", "Unspecified"),
          ],
          [t("原始引用", "Reference"), edge.reference],
          [
            t("关联资产 / 范围", "Asset / scope"),
            edge.asset &&
              edge.asset + " · " + (names[edge.scope] ?? edge.scope),
          ],
          [t("推导规则", "Rule"), edge.rule_version],
          [t("输入证据", "Input evidence"), edge.input_refs.join(" · ")],
        ].map(
          ([k, v]) =>
            v && (
              <div key={k}>
                <dt>{k}</dt>
                <dd>{v}</dd>
              </div>
            ),
        )}
      </dl>
      {s && (
        <>
          <h3>
            {s.title} · {s.source}
          </h3>
          <p className="original">{s.text}</p>
          <small>{s.url}</small>
          <button
            className="link"
            onClick={() => go("feed", s.event_id, s.observed_at)}
          >
            {t("回到资料获知时刻", "View at acquisition")}
            <ArrowUpRight />
          </button>
        </>
      )}
      {c && (
        <button onClick={() => go("assets", c.snapshot, asOf)}>
          {t("查看清单批次", "Open inventory snapshot")}
        </button>
      )}
      {edge.from.kind === "report" && !asOf && (
        <button onClick={() => go("reports", edge.from.key)}>
          {t("查看原简报", "Open report")}
        </button>
      )}
      {!!related.length && (
        <details open>
          <summary>
            {t("相同节点间的其他证据", "Other links between these nodes")}
          </summary>
          {related.map((e) => (
            <button className="list-row" key={e.id} onClick={() => inspect(e)}>
              <strong>{names[e.relation]}</strong>
              <span>{e.reference}</span>
              <Badge state={e.status} />
            </button>
          ))}
        </details>
      )}
    </Modal>
  );
}

export function Graph() {
  const { selected, t, call, asOf, cycle, go } = useUI();
  const [q, search] = useState("");
  const list = useData(
    () =>
      selected
        ? Promise.resolve(undefined)
        : call("events", { query: { q, limit: 50 } }, asOf),
    [q, selected, asOf, cycle],
  );
  if (selected) return <Explorer id={selected} key={selected + (asOf ?? "")} />;
  return (
    <section className="scroll padded">
      <Title
        title={t("证据图谱", "Evidence graph")}
        subtitle={t(
          "选择事件，从一跳关系开始。",
          "Choose an event and explore its immediate neighbors.",
        )}
      />
      <input
        type="search"
        placeholder={t(
          "检索事件、公告编号或产品",
          "Search events, advisory IDs or products",
        )}
        aria-label={t("检索事件", "Find an event")}
        value={q}
        onChange={(e) => search(e.target.value)}
      />
      <section className="pane">
        {!list.data || list.error ? (
          <Load {...list} />
        ) : !list.data.items.length ? (
          <Empty title={t("没有匹配的事件", "No matching events")} />
        ) : (
          list.data.items.map((e) => (
            <button
              className="list-row"
              key={e.id}
              onClick={() => go("graph", e.id, asOf)}
            >
              <Network />
              <span>
                {e.title}
                <small>
                  {e.id} · {e.product}
                </small>
              </span>
              <ChevronRight />
            </button>
          ))
        )}
        {list.data?.next && (
          <small>
            {t(
              "仅显示前 50 条，请缩小检索范围，或从情报流打开。",
              "Top 50 results. Refine your search or open from Intelligence.",
            )}
          </small>
        )}
      </section>
    </section>
  );
}
function Explorer({ id }: { id: string }) {
  const { t, call, asOf, cycle, go, format, home, setTime, fail } = useUI();
  const [trail, visit] = useState<GraphNode[]>([]),
    [asset, filter] = useState(""),
    [table, mode] = useState(() => innerWidth < 810),
    [compact, reduce] = useState(false),
    [latest, rules] = useState(false);
  const [cursors, more] = useState<string[]>([]),
    [edge, inspect] = useState<Edge>(),
    [clock, when] = useState(asOf ?? ""),
    [compare, show] = useState(false);
  const d = useData(
    () => call("detail", { id, current_rules: latest }, asOf),
    [id, latest, asOf, cycle],
  );
  const focus = trail.at(-1)?.id ?? "";
  const result = useData(
    () =>
      call(
        "graph",
        {
          query: {
            event_id: id,
            focus,
            asset,
            compact,
            current_rules: latest,
            cursor: cursors.at(-1),
          },
        },
        asOf,
      ),
    [id, asset, compact, latest, cursors, focus, asOf, cycle],
  );
  const g = result.data,
    detail = d.data;
  function expand(n: GraphNode) {
    const i = trail.findIndex((x) => x.id === n.id);
    visit(
      n.kind === "event" ? [] : i >= 0 ? trail.slice(0, i + 1) : [...trail, n],
    );
    more([]);
  }
  return (
    <section className="scroll padded">
      <Title
        title={t("证据图谱", "Evidence graph")}
        subtitle={id + " · " + (detail?.frame.events[0]?.title ?? "")}
      >
        <button onClick={() => go("feed", id, asOf)}>
          <FileText />
          {t("事件详情", "Event details")}
        </button>
        <button onClick={() => go("tasks", id, asOf)}>
          {t("处置任务", "Tasks")}
          <ArrowUpRight />
        </button>
        <button disabled={!detail} onClick={() => show(true)}>
          <GitCompareArrows />
          {t("对比时点", "Compare frames")}
        </button>
      </Title>
      <div className="row wrap">
        <form
          className="row wrap grow"
          onSubmit={(e) => {
            e.preventDefault();
            if (!valid(clock) || Date.parse(clock) > Date.parse(home.now))
              return fail({ code: "invalid_time" });
            setTime(clock);
          }}
        >
          <input
            type="text"
            className="grow"
            aria-label={t("回放时刻", "Replay time")}
            placeholder={home.now}
            list="frame-times"
            value={clock}
            onChange={(e) => when(e.target.value)}
          />
          <datalist id="frame-times">
            {detail &&
              instants(detail).map((v) => (
                <option key={v} value={v}>
                  {format(v)}
                </option>
              ))}
          </datalist>
          <button disabled={!clock}>
            <Clock3 />
            {t("回放", "Replay")}
          </button>
        </form>
        <select
          className="fit"
          aria-label={t("项目过滤", "Project filter")}
          value={asset}
          onChange={(e) => {
            filter(e.target.value);
            more([]);
          }}
        >
          <option value="">
            {t("所有项目与设备", "All projects and devices")}
          </option>
          {[...new Set(detail?.components.map((v) => v.asset))]
            .sort()
            .map((s) => (
              <option value={s} key={s}>
                {s}
              </option>
            ))}
        </select>
        {asOf && (
          <label className="check">
            <input
              type="checkbox"
              checked={latest}
              onChange={(e) => {
                rules(e.target.checked);
                more([]);
              }}
            />
            {t("用现行策略重算", "Apply current rules")}
          </label>
        )}
      </div>
      <section className="pane graph-pane">
        <div className="row between wrap">
          <div className="row wrap">
            <button
              className="quiet"
              onClick={() => go("graph", undefined, asOf)}
            >
              <ArrowLeft />
              {t("事件列表", "Events")}
            </button>
            <button
              className="link"
              onClick={() => {
                visit([]);
                more([]);
              }}
            >
              {id}
            </button>
            {trail.map((node) => (
              <button
                className="link"
                key={node.id}
                onClick={() => expand(node)}
              >
                <ChevronRight />
                {shorten(node.label, 26)}
              </button>
            ))}
          </div>
          <div className="row wrap">
            <label className="check">
              <input
                type="checkbox"
                checked={compact}
                onChange={(e) => {
                  reduce(e.target.checked);
                  more([]);
                }}
              />
              {t("精简", "Compact")}
            </label>
            <div className="segmented">
              <button aria-pressed={!table} onClick={() => mode(false)}>
                <Network />
                {t("图形", "Graph")}
              </button>
              <button aria-pressed={table} onClick={() => mode(true)}>
                <Table2 />
                {t("表格", "Table")}
              </button>
            </div>
          </div>
        </div>
        {!detail || d.error ? (
          <Load {...d} />
        ) : !g || result.error || result.loading ? (
          <Load
            {...result}
            retry={() => {
              more([]);
              result.retry();
            }}
          />
        ) : !g.edges.length ? (
          <Empty title={t("当前条件下无关联", "No matching relationships")}>
            <button
              onClick={() => {
                visit([]);
                filter("");
                reduce(false);
                more([]);
              }}
            >
              {t("重置条件", "Reset")}
            </button>
          </Empty>
        ) : (
          <>
            <div className="row between wrap graph-meta">
              <small>
                {g.nodes.length} {t("个节点", "nodes")} · {g.edges.length}{" "}
                {t("条有向边", "directed links")} ·{" "}
                {t("合并重复端点", "Merged duplicates")} {g.duplicate_nodes}
              </small>
              <small>
                {format(g.as_of)} ·{" "}
                {latest
                  ? t("现行策略", "Current policy")
                  : t("按当时判断", "As observed")}
              </small>
            </div>
            {(g.next || cursors.length > 0) && (
              <div className="row wrap notice">
                <b>
                  {g.truncated
                    ? t(
                        g.truncated === "node_limit"
                          ? "本页达到节点上限"
                          : "本页达到关系上限",
                        "Display budget reached",
                      )
                    : t("最后一页", "Final page")}
                </b>
                <small>
                  120 {t("节点", "nodes")} / 240 {t("关系", "links")}
                </small>
                <button
                  disabled={!cursors.length}
                  onClick={() => more(cursors.slice(0, -1))}
                >
                  {t("上一页", "Previous")}
                </button>
                {g.next && (
                  <button onClick={() => more([...cursors, g.next!])}>
                    {t("继续加载", "Continue")}
                  </button>
                )}
              </div>
            )}
            {table ? (
              <EdgeTable graph={g} focus={expand} inspect={inspect} />
            ) : (
              <Diagram graph={g} focus={expand} inspect={inspect} />
            )}
            <p className="status-line">
              <History />
              {t(
                "点击节点展开一跳，点击关系查看依据。实线为确认，虚线为需核对，点线为已取代或撤回。",
                "Select a node to expand, or a link for evidence. Solid is confirmed, dashed needs review, dotted is superseded or withdrawn.",
              )}
            </p>
            {edge && (
              <EdgeDetail
                graph={g}
                focus={expand}
                inspect={inspect}
                edge={edge}
                detail={detail}
                close={() => inspect(undefined)}
              />
            )}
          </>
        )}
      </section>
      {compare && detail && (
        <CompareFrames
          detail={detail}
          close={() => show(false)}
          current={latest}
        />
      )}
    </section>
  );
}
function instants(d: Detail) {
  return [
    ...new Set([
      ...d.articles.map((a) => a.observed_at),
      ...d.components.map((c) => c.observed_at),
      ...d.frame.history.map((t) => t.updated_at),
    ]),
  ].sort((a, b) => Date.parse(a) - Date.parse(b));
}

export function CompareFrames({
  detail,
  close,
  current = false,
}: {
  detail: Detail;
  close: () => void;
  current?: boolean;
}) {
  const { t, call, asOf, home, go, format, refresh, notify, fail } = useUI(),
    names = words(t);
  const times = instants(detail),
    id = detail.frame.events[0].id;
  const [from, start] = useState(detail.articles[0]?.observed_at ?? times[0]),
    [to, end] = useState(asOf ?? times.at(-1) ?? home.now),
    [latest, setRules] = useState(current);
  const [report, choose] = useState(""),
    [busy, wait] = useState(false);
  const span = { from, to, event_id: id, current_rules: latest };
  const result = useData(async () => {
    if (!valid(from) || !valid(to)) throw { code: "invalid_time" };
    return call("compare", { span }, asOf);
  }, [from, to, latest, asOf]);
  const reports = useReportIndex(!asOf);
  const d = result.data;
  async function append() {
    wait(true);
    try {
      const r = await call("add_difference", { report_id: report, span });
      refresh();
      notify(t("已另存简报修订", "Report revision saved"));
      go("reports", r.id);
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  return (
    <Modal title={t("对比时点", "Compare frames")} close={close} wide>
      <div className="columns">
        {[from, to].map((value, i) => (
          <label key={i}>
            {i === 0 ? t("起始时点", "From") : t("结束时点", "To")}
            <input
              value={value}
              onChange={(e) => (i === 0 ? start : end)(e.target.value)}
              list="compare-times"
            />
            <small>{format(value)}</small>
          </label>
        ))}
      </div>
      <datalist id="compare-times">
        {times.map((v) => (
          <option key={v} value={v}>
            {format(v)}
          </option>
        ))}
      </datalist>
      <div className="row wrap graph-meta">
        {times.map((v) => (
          <button
            key={v}
            onClick={() => (Date.parse(v) < Date.parse(to) ? start(v) : end(v))}
          >
            {format(v, true)}
          </button>
        ))}
      </div>
      <label className="check">
        <input
          type="checkbox"
          checked={latest}
          onChange={(e) => setRules(e.target.checked)}
        />
        {t(
          "使用现行策略重算两个时点（只读）",
          "Recalculate both with current rules (read only)",
        )}
      </label>
      {result.loading || result.error || !d ? (
        <Load {...result} />
      ) : (
        <>
          <div className="subtle-box">
            <p>
              {t("新增资料", "Added")} · {d.added.join(" · ") || "—"}
            </p>
            <p>
              {t("撤回", "Withdrawn")} · {d.withdrawn.join(" · ") || "—"}
            </p>
            <p>
              {t("移出事件", "Moved")} · {d.moved.join(" · ") || "—"}
            </p>
          </div>
          {!!d.changes.length && (
            <div className="tablewrap">
              <table>
                <thead>
                  <tr>
                    <th>{t("变化字段", "Changed fields")}</th>
                    <th>{t("之前", "Before")}</th>
                    <th>{t("之后", "After")}</th>
                  </tr>
                </thead>
                <tbody>
                  {d.changes.map((row) => (
                    <tr key={row.field}>
                      <td>{names[row.field] ?? row.field}</td>
                      {[row.before, row.after].map((v, i) => (
                        <td key={i}>
                          <DiffValue data={v} field={row.field} />
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <h3>
            {t("处置变化", "Assessment changes")} · {d.tasks.length}
          </h3>
          {d.reference_only > 0 && (
            <small>
              {t("仅更新证据引用", "Reference changes only")} ·{" "}
              {d.reference_only}
            </small>
          )}
          {d.tasks.map((c) => (
            <div className="list-row" key={(c.after ?? c.before)!.id}>
              <span>
                <b>
                  {(c.after ?? c.before)!.asset} ·{" "}
                  {(c.after ?? c.before)!.product}
                </b>
                <small>
                  {c.before?.fixed ?? "?"} → {c.after?.fixed ?? "?"} ·{" "}
                  {c.after?.reasons.map((r) => names[r] ?? r).join(" · ")}
                </small>
              </span>
              {c.before && <Badge state={c.before.state} />}
              <ArrowRight />
              {c.after && <Badge state={c.after.state} />}
            </div>
          ))}
          <div className="row between wrap graph-meta">
            <button onClick={() => go("feed", id, d.from)} disabled={!d.before}>
              {t("打开起始快照", "Open earlier frame")}
            </button>
            <button onClick={() => go("feed", id, d.to)} disabled={!d.after}>
              {t("打开结束快照", "Open later frame")}
            </button>
          </div>
          {!asOf && (
            <div className="row wrap">
              <select
                className="grow"
                aria-label={t("目标简报", "Destination report")}
                value={report}
                onChange={(e) => choose(e.target.value)}
              >
                <option value="">
                  {t(
                    "选择简报，另存带附录的修订",
                    "Select a report for a new revision",
                  )}
                </option>
                {reports.data?.items.map((r) => (
                  <option value={r.id} key={r.id}>
                    {r.title} · {r.key.split("/")[1]} · v{r.revision}
                  </option>
                ))}
              </select>
              {reports.pager(() => choose(""))}
              {!!reports.error && <Load {...reports} />}
              <button disabled={!report || busy} onClick={append}>
                <FilePlus2 />
                {t("加入简报", "Add to report")}
              </button>
            </div>
          )}
        </>
      )}
    </Modal>
  );
}
function DiffValue({ data, field }: { data: unknown; field: string }) {
  const { t } = useUI();
  if (!data && data !== false && data !== 0) return <>—</>;
  if (typeof data !== "object") return <code>{String(data)}</code>;
  if (field === "rules") {
    const terms = data as Record<string, Article["rules"]>;
    return (
      <>
        {Object.entries(terms).map(([source, rules]) => (
          <div key={source}>
            <b>{source}</b>
            {rules.map((r, i) => (
              <p key={i}>
                {r.ecosystem} {r.package} {r.platform} {r.branch}{" "}
                <code>
                  {r.same_branch && t("限同分支 ", "same branch ")}
                  {r.exclusive_start || !r.introduced ? "(" : "["}
                  {r.introduced ?? "−∞"}, {r.end ?? r.fixed ?? "+∞"}
                  {r.inclusive_end ? "]" : ")"}
                </code>{" "}
                {r.fixed && " → " + r.fixed}
              </p>
            ))}
            <details>
              <summary>JSON</summary>
              <code>{JSON.stringify(rules)}</code>
            </details>
          </div>
        ))}
      </>
    );
  }
  return <code>{JSON.stringify(data)}</code>;
}
