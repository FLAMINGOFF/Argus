import {
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  ChevronRight,
  Clock3,
  FilePlus2,
  FileText,
  GitCommitHorizontal,
  GitCompareArrows,
  HardDrive,
  Hash,
  ListChecks,
  Network,
  Newspaper,
  Package,
  Radio,
  Search,
  Table2,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import {
  Badge,
  Empty,
  labels,
  Load,
  Modal,
  ruleText,
  Title,
  useData,
  useUI,
  type T,
} from "./ui";
import type { Article, Detail, EventRow, Task } from "./api";
import { Mark } from "./Brand";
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
/** Wide characters take about twice the space of Latin ones. */
const units = (text: string) =>
  Array.from(text).reduce((sum, c) => sum + (c <= "\u00ff" ? 1 : 1.85), 0);
/** Cut a label to the room it has. */
function clip(text: string, room: number) {
  if (units(text) <= room) return text;
  let kept = "";
  for (const c of text) {
    if (units(kept + c) > room - 1) break;
    kept += c;
  }
  return kept.trimEnd() + "…";
}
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
const KINDS: Record<string, LucideIcon> = {
  revision: FileText,
  report: Newspaper,
  vulnerability: Hash,
  fix: Wrench,
  event: Radio,
  component: Package,
  version: GitCommitHorizontal,
  asset: HardDrive,
  task: ListChecks,
};
const ranks = Object.keys(KINDS);
// The first four kinds say something. The others are what it is said about.
const SPEAKING = 4;
const PITCH = 66;
/** The drawing narrows with the page until its labels need the space. */
function measure(room: number) {
  const width = Math.min(1100, Math.max(760, room));
  const give = (width - 760) / 340;
  return {
    width,
    node: 156 + 56 * give,
    hub: 164 + 60 * give,
    label: 100 + 12 * give,
    lead: 8 + 12 * give,
  };
}
const closed = (e: Edge) => ["withdrawn", "superseded"].includes(e.status);
const stroke = (e: Edge) =>
  closed(e) ? "retired" : e.status === "confirmed" ? "verified" : "uncertain";

/** Evidence on the left, what it concerns on the right, unless one side would
 * grow much longer than the other. */
function arrange(g: GraphData) {
  const nodes = g.nodes
    .filter((n) => n.id !== g.focus)
    .sort(
      (a, b) =>
        ranks.indexOf(a.kind) - ranks.indexOf(b.kind) ||
        a.label.localeCompare(b.label),
    );
  const half = Math.ceil(nodes.length / 2);
  const speaking = nodes.filter((n) => ranks.indexOf(n.kind) < SPEAKING).length;
  const split =
    speaking && speaking < nodes.length && Math.abs(speaking - half) < 4
      ? speaking
      : half;
  const links = new Map<string, Edge[]>();
  for (const e of g.edges) {
    const other = e.from.id === g.focus ? e.to : e.from;
    links.set(other.id, [...(links.get(other.id) ?? []), e]);
  }
  const height = Math.max(4, split, nodes.length - split) * PITCH + PITCH * 0.6;
  // A long list keeps its centre in the first screen.
  const cy = Math.min(height / 2, 290);
  return {
    height,
    cy,
    rows: nodes.map((node, i) => {
      const left = i < split;
      const count = left ? split : nodes.length - split;
      return {
        node,
        left,
        y: height / 2 + ((left ? i : i - split) - (count - 1) / 2) * PITCH,
        edges: links
          .get(node.id)!
          .sort(
            (a, b) =>
              Number(closed(a)) - Number(closed(b)) ||
              Date.parse(b.observed_at) - Date.parse(a.observed_at),
          ),
      };
    }),
  };
}

function Diagram({ graph: g, focus, inspect }: Display) {
  const { t } = useUI(),
    names = words(t);
  const canvas = useRef<HTMLDivElement>(null);
  const [room, resize] = useState(1100);
  const { height, cy, rows } = useMemo(() => arrange(g), [g]);
  const { width, node: wide, hub, label: space, lead } = measure(room);
  const center = g.nodes.find((n) => n.id === g.focus)!;
  const cx = width / 2;
  useLayoutEffect(() => {
    const box = canvas.current!;
    const fit = () => resize(box.clientWidth);
    fit();
    const watch = new ResizeObserver(fit);
    watch.observe(box);
    return () => watch.disconnect();
  }, []);
  useLayoutEffect(() => {
    const box = canvas.current!;
    box.scrollLeft = (box.scrollWidth - box.clientWidth) / 2;
  }, [g, width]);
  const face = (n: GraphNode, width: number) => {
    const Icon = KINDS[n.kind] ?? Hash;
    return (
      <>
        <title>{n.label}</title>
        <rect x={-width / 2} y="-25" width={width} height="50" rx="11" />
        {n.kind === "event" ? (
          <Mark x={10 - width / 2} y="-13" width={26} height={26} />
        ) : (
          <Icon x={14 - width / 2} y="-8.5" size={17} strokeWidth={1.8} />
        )}
        <text x={42 - width / 2} y="-4" className="kind">
          {names[n.kind] ?? n.kind}
        </text>
        <text x={42 - width / 2} y="13">
          {clip(n.label.replace(/^https?:\/\//, ""), (width - 54) / 6.9)}
        </text>
      </>
    );
  };
  return (
    <div className="diagram" ref={canvas}>
      <svg
        viewBox={"0 0 " + width + " " + height}
        style={{ minWidth: width }}
        role="group"
        aria-label={t("可交互关系图", "Interactive graph")}
      >
        <defs>
          {["verified", "uncertain", "retired"].map((k) => (
            <marker
              key={k}
              id={"arr-" + k}
              viewBox="0 0 10 10"
              refX="8"
              refY="5"
              markerWidth="8"
              markerHeight="8"
              markerUnits="userSpaceOnUse"
              orient="auto-start-reverse"
            >
              <path d="M0 .8 9 5 0 9.2Z" className={"arr " + k} />
            </marker>
          ))}
        </defs>
        {rows.map(({ node, edges, left, y }) => {
          const edge = edges[0],
            forward = edge.from.id === center.id,
            kind = stroke(edge),
            side = left ? -1 : 1;
          const begin = cx + side * (hub / 2 + 3),
            end = cx + side * (cx - wide - 5),
            label = end - side * (lead + space / 2),
            turn = label - side * (space / 2 + 4),
            bow = side * Math.min(52, Math.abs(turn - begin) * 0.64);
          const path = `M${begin} ${cy}C${begin + bow} ${cy} ${turn - bow} ${y} ${turn} ${y}L${end} ${y}`;
          const relation =
            names[edge.relation] +
            (edges.length > 1 ? " +" + (edges.length - 1) : "");
          // The line runs up to the words, however long they are.
          const gap = Math.min(
            space,
            Math.max(units(relation) + 2.5, units(names[edge.status])) * 6.3 +
              14,
          );
          return (
            <g key={node.id}>
              <g
                className={"graph-edge " + kind}
                {...interactive(
                  () => inspect(edge),
                  edge.from.label +
                    " " +
                    names[edge.relation] +
                    " " +
                    edge.to.label,
                )}
              >
                <title>{relation + " · " + names[edge.status]}</title>
                <path
                  d={path}
                  className="wire"
                  markerEnd={forward ? "url(#arr-" + kind + ")" : undefined}
                  markerStart={!forward ? "url(#arr-" + kind + ")" : undefined}
                />
                <path d={path} className="reach" />
                <g transform={"translate(" + label + "," + y + ")"}>
                  <rect x={-gap / 2} y="-18" width={gap} height="36" rx="9" />
                  <text y="-2">
                    {(forward === left ? "← " : "→ ") + relation}
                  </text>
                  <text y="12.5" className="state">
                    {names[edge.status]}
                  </text>
                </g>
              </g>
              <g
                transform={
                  "translate(" +
                  (cx + side * (cx - wide / 2 - 1)) +
                  "," +
                  y +
                  ")"
                }
                className="graph-node"
                {...interactive(
                  () => focus(node),
                  t("展开 ", "Expand ") + node.label,
                )}
              >
                {face(node, wide)}
              </g>
            </g>
          );
        })}
        <g transform={"translate(" + cx + "," + cy + ")"} className="graph-hub">
          {face(center, hub)}
        </g>
      </svg>
    </div>
  );
}
function Legend() {
  const { t } = useUI();
  return (
    <div className="legend">
      <ul>
        {[
          ["verified", t("已确认", "Confirmed")],
          ["uncertain", t("需核对", "Needs review")],
          ["retired", t("已取代或撤回", "Superseded or withdrawn")],
        ].map(([kind, name]) => (
          <li key={kind}>
            <svg viewBox="0 0 30 8" aria-hidden="true" className={kind}>
              <path className="wire" d="M1 4h28" />
            </svg>
            {name}
          </li>
        ))}
      </ul>
      <p>
        {t(
          "点击节点展开一跳，点击关系查看依据。",
          "Select a node to expand it, or a link for its evidence.",
        )}
      </p>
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
      <table className="spread">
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
                <small className="ref">{e.reference}</small>
              </td>
              <td>
                {node(e.to)}
                <small>{names[e.to.kind]}</small>
              </td>
              <td>
                <Badge state={e.status} />
              </td>
              <td>
                <time dateTime={e.observed_at}>{format(e.observed_at)}</time>
              </td>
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
  const node = (n: GraphNode) => (
    <button
      disabled={n.id === graph.focus}
      onClick={() => {
        focus(n);
        close();
      }}
    >
      {n.label}
    </button>
  );
  return (
    <Modal title={t("关系依据", "Relationship evidence")} close={close} wide>
      <div className="triple">
        {node(edge.from)}
        <span>
          {names[edge.relation]}
          <ArrowRight />
        </span>
        {node(edge.to)}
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
          <blockquote>
            <div>
              <b>{s.title}</b>
              {s.source}
            </div>
            <p>{s.text}</p>
          </blockquote>
          <div className="row between wrap">
            <small className="break">{s.url !== s.source && s.url}</small>
            <button
              className="link"
              onClick={() => go("feed", s.event_id, s.observed_at)}
            >
              {t("回到资料获知时刻", "View at acquisition")}
              <ArrowUpRight />
            </button>
          </div>
        </>
      )}
      {(c || (edge.from.kind === "report" && !asOf)) && (
        <div className="row wrap">
          {c && (
            <button onClick={() => go("assets", c.snapshot, asOf)}>
              <HardDrive />
              {t("查看清单批次", "Open inventory snapshot")}
            </button>
          )}
          {edge.from.kind === "report" && !asOf && (
            <button onClick={() => go("reports", edge.from.key)}>
              <Newspaper />
              {t("查看原简报", "Open report")}
            </button>
          )}
        </div>
      )}
      {!!related.length && (
        <details open>
          <summary>
            {t("相同节点间的其他证据", "Other links between these nodes")}
          </summary>
          <div>
            {related.map((e) => (
              <button
                className="list-row"
                key={e.id}
                onClick={() => inspect(e)}
              >
                <span>
                  {names[e.relation]}
                  <small className="ref">{e.reference}</small>
                </span>
                <Badge state={e.status} />
              </button>
            ))}
          </div>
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
      <div className="row toolbar">
        <div className="searchbox">
          <Search />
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
        </div>
      </div>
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
              <span>
                {e.title}
                <small>
                  <span className="ref">{e.id}</span> · {e.product}
                </small>
              </span>
              <ChevronRight />
            </button>
          ))
        )}
        {list.data?.next && (
          <small className="muted">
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
      <div className="row wrap graph-tools">
        <form
          className="row"
          onSubmit={(e) => {
            e.preventDefault();
            if (!valid(clock) || Date.parse(clock) > Date.parse(home.now))
              return fail({ code: "invalid_time" });
            setTime(clock);
          }}
        >
          <input
            type="text"
            aria-label={t("回放时刻", "Replay time")}
            placeholder={home.now.replace(/\.\d+/, "")}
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
        <div className="row view">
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
      <section className="pane graph-pane">
        <div className="row wrap trail">
          <button className="link" onClick={() => go("graph", undefined, asOf)}>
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
            <button className="link" key={node.id} onClick={() => expand(node)}>
              <ChevronRight />
              {clip(node.label.replace(/^https?:\/\//, ""), 26)}
            </button>
          ))}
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
              <div className="notice row wrap">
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
            {!table && <Legend />}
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
              <table className="spread">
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
              <p key={i}>{ruleText(r, t)}</p>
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
