import messages from "./failures.json";
import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { flushSync } from "react-dom";
import { AlertCircle, LoaderCircle, RefreshCw, X } from "lucide-react";
import type { Call, Failure, Home, Query, Task, Rule } from "./api";
import { Rest } from "./Brand";
export type T = (zh: string, en: string) => string;
export type Page =
  | "today"
  | "feed"
  | "assets"
  | "tasks"
  | "graph"
  | "research"
  | "reports"
  | "exchange"
  | "sources"
  | "settings";
export type UI = {
  home: Home;
  workspaceName: string;
  leave: () => void;
  call: Call;
  t: T;
  format: (date?: string | number, short?: boolean) => string;
  refresh: () => void;
  cycle: number;
  go: (page: Page, id?: string, asOf?: string) => void;
  selected?: string;
  asOf?: string;
  setTime: (time?: string) => void;
  openImport: (format?: string) => void;
  notify: (message: string) => void;
  fail: (error: unknown) => void;
};
export const AppContext = createContext<UI | null>(null);
export const useUI = () => useContext(AppContext)!;
// WebKit can clear isComposing before dispatching the IME's final keydown.
export function composing(event: KeyboardEvent) {
  return event.isComposing || event.keyCode === 229;
}

export function useNavigationDrawer() {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const sidebar = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!open) return;
    sidebar.current
      ?.querySelector<HTMLElement>('[aria-current="page"]')
      ?.focus();
    const narrow = window.matchMedia("(max-width: 1279px)");
    const onResize = () => {
      if (!narrow.matches) setOpen(false);
    };
    const dismiss = (event: KeyboardEvent) => {
      if (
        event.key !== "Escape" ||
        event.repeat ||
        event.defaultPrevented ||
        composing(event) ||
        document.querySelector("dialog[open]")
      )
        return;
      event.preventDefault();
      setOpen(false);
      trigger.current?.focus();
    };
    narrow.addEventListener("change", onResize);
    document.addEventListener("keydown", dismiss);
    return () => {
      narrow.removeEventListener("change", onResize);
      document.removeEventListener("keydown", dismiss);
    };
  }, [open]);
  return { open, setOpen, trigger, sidebar };
}

const failures: Readonly<Record<string, readonly string[]>> = messages;

export function errorLabel(t: T, error: unknown, includeCode = false) {
  const value = (error as Failure | undefined)?.code;
  const code =
    typeof value === "string" && /^[a-z][a-z0-9_]{0,63}$/.test(value)
      ? value
      : "";
  const pair = Object.hasOwn(failures, code) ? failures[code] : undefined;
  const message = pair
    ? t(pair[0], pair[1])
    : t("未完成操作，请检查输入或重试。", "Check the input and retry.");
  return code && (includeCode || !pair) ? message + " · " + code : message;
}

export function useData<TValue>(
  load: () => Promise<TValue>,
  deps: unknown[],
  {
    enabled = true,
    syncRefresh = false,
  }: { enabled?: boolean; syncRefresh?: boolean } = {},
) {
  const [data, set] = useState<TValue>(),
    [error, fail] = useState<unknown>(),
    [tick, retry] = useState(0),
    [loading, wait] = useState(enabled);
  useEffect(() => {
    let current = true;
    fail(undefined);
    wait(enabled);
    if (!enabled) {
      set(undefined);
      return;
    }
    // Paint a new view or search result in the turn that delivered it.
    // A background refresh can keep its visible value while React schedules it.
    const settle = (answer: () => void) => {
      if (!current) return;
      const publish = () => {
        answer();
        wait(false);
      };
      if (data === undefined || syncRefresh) flushSync(publish);
      else publish();
    };
    load().then(
      (v) => settle(() => set(v)),
      (e) => settle(() => fail(e)),
    );
    return () => {
      current = false;
    };
  }, [...deps, tick, enabled, syncRefresh]);
  return {
    data: enabled ? data : undefined,
    error,
    loading,
    retry: () => retry((x) => x + 1),
  };
}

// Other panels keep their previous response on refresh. Search must never
// offer that response for selection under a different filter or replay time.
export function useEventPage(query: Query) {
  const { call, asOf, cycle } = useUI();
  const result = useData(
    async () => ({
      query,
      asOf,
      page: await call("events", { query }, asOf),
    }),
    [call, query, asOf, cycle],
    { syncRefresh: true },
  );
  const data =
    result.data?.query === query && result.data.asOf === asOf
      ? result.data.page
      : undefined;
  return { ...result, data };
}

export function Load({
  error,
  retry,
}: {
  error?: unknown;
  retry?: () => void;
}) {
  const { t } = useUI();
  return (
    <div className="placeholder" role="status">
      {error ? (
        <>
          <AlertCircle />
          {errorLabel(t, error)}
          {retry && (
            <button onClick={retry}>
              <RefreshCw />
              {t("重试", "Retry")}
            </button>
          )}
        </>
      ) : (
        <>
          <LoaderCircle className="spin" />
          {t("加载中", "Loading")}
        </>
      )}
    </div>
  );
}
export function Empty({
  title,
  children,
}: {
  title: string;
  children?: ReactNode;
}) {
  return (
    <section className="placeholder">
      <Rest />
      <h3>{title}</h3>
      {children}
    </section>
  );
}
export function Modal({
  title,
  close,
  children,
  wide = false,
}: {
  title: string;
  close: () => void;
  children: ReactNode;
  wide?: boolean;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  // Closing before the element leaves the page hands focus back to its opener.
  useLayoutEffect(() => {
    const d = ref.current!;
    d.showModal();
    d.querySelector<HTMLElement>("[data-focus]")?.focus();
    return () => d.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className={wide ? "wide" : ""}
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
      onClick={(e) => {
        if (e.target === ref.current) close();
      }}
      aria-label={title}
    >
      <div className="modal-head">
        <h2>{title}</h2>
        <button
          type="button"
          className="icon"
          onClick={close}
          aria-label="关闭 Close"
        >
          <X />
        </button>
      </div>
      <div className="modal-body">{children}</div>
    </dialog>
  );
}
export function labels(t: T): Record<string, string> {
  return {
    confirmed: t("已确认", "Confirmed"),
    supported: t("有支持待复核", "Supported"),
    superseded: t("已取代", "Superseded"),
    candidate: t("未证实", "Candidate"),
    reopened: t("重新打开", "Reopened"),
    open: t("待处理", "Open"),
    needs_review: t("待核实", "Needs review"),
    unaffected: t("已满足", "Unaffected"),
    verified: t("已验证", "Verified"),
    in_progress: t("处理中", "In progress"),
    deferred: t("已暂缓", "Deferred"),
    pending_verification: t("待验证", "Pending verification"),
    affected: t("受影响", "Affected"),
    conflict: t("存在冲突", "Conflict"),
    withdrawn: t("已撤回", "Withdrawn"),
    unknown: t("未知", "Unknown"),
    advisory: t("公告", "Advisory"),
    reprint: t("转载", "Reprint"),
    independent: t("独立研究", "Independent study"),
    signal: t("风险信号", "Signal"),
    paper: t("论文", "Paper"),
    vendor: t("厂商公告", "Vendor"),
    government: t("政府公告", "Government"),
    open_source: t("开源生态", "Open source"),
    research: t("安全研究", "Research"),
    papers: t("学术论文", "Papers"),
    api: t("直连", "API"),
    select: t("按编号", "By ID"),
    manual: t("手动导入", "Manual"),
    link: t("仅链接", "Link only"),
    feed: t("通用订阅", "Feed"),
    review: t("核实", "Review"),
    review_first: t("优先核实", "Urgent review"),
    clear: t("满足要求", "Clear"),
    in_range: t("版本落在影响范围内", "In affected range"),
    outside_range: t("不在影响区间内", "Outside the affected range"),
    missing_version: t("缺少实测版本", "Missing observed version"),
    incomplete_inventory: t("清单覆盖不完整", "Incomplete coverage"),
    different_branch: t("维护分支不同", "Different maintenance branch"),
    missing_range: t("缺少版本范围", "Missing version range"),
    conflicting_sources: t(
      "来源的版本条件不一致",
      "Conflicting version claims",
    ),
    epss_missing: t("缺少 EPSS", "No EPSS score"),
    epss_stale_osv: t("建议刷新", "Refresh recommended"),
    epss_stale: t("EPSS 已过期", "Stale EPSS"),
    missing_platform_or_namespace: t(
      "缺平台、架构、分支或生态信息",
      "Missing platform, architecture, branch or ecosystem",
    ),
    missing_configuration: t("未确认配置前提", "Unconfirmed configuration"),
    distribution_or_range_unconfirmed: t(
      "需确认发行版回补规则或版本范围",
      "Check backports or version range",
    ),
    explicit_inclusion: t("版本在明确列出的影响列表内", "Explicitly included"),
    explicit_exclusion: t("明确排除此版本", "Explicitly excluded"),
    below_lower_bound: t("低于影响区间下界", "Below lower bound"),
    unsupported_version: t("没有适用的比较器", "Unsupported version"),
    invalid_range: t("版本区间异常", "Invalid version range"),
    invalid_exclusion: t("排除的版本格式异常", "Invalid exclusion"),
    scope_changed: t(
      "影响范围已变化，需核实",
      "Scope changed, review required",
    ),
    unlisted_version: t("未明确列出此版本", "Version not listed"),
    critical_severity: t("厂商标记严重", "Critical severity"),
    critical_exposure_check: t(
      "涉及关键资产与已知利用证据",
      "Critical asset and known exploitation",
    ),
    confirmed_exploitation: t("厂商确认现实利用", "Confirmed exploitation"),
    epss_percentile: t("EPSS 百分位达到阈值", "EPSS percentile threshold"),
    cvss: t("CVSS 达到阈值", "CVSS threshold"),
    kev: t("列入 KEV", "Listed in KEV"),
    critical_asset: t("关键资产", "Critical asset"),
    direct: t("直接依赖", "Direct"),
    transitive: t("间接依赖", "Transitive"),
    development: t("开发依赖", "Development"),
    deployed: t("实际部署", "Deployment"),
    source: t("源代码", "Source"),
    build: t("构建产物", "Build"),
    complete: t("完整", "Complete"),
    partial: t("部分", "Partial"),
  };
}
// What is settled, what needs another look and what has gone wrong. Everything
// else is work in hand and stays in the text colour.
const settled = [
  "verified",
  "unaffected",
  "accepted",
  "done",
  "ok",
  "confirmed",
  "clear",
];
const unsettled = [
  "reopened",
  "needs_review",
  "affected",
  "conflict",
  "unknown",
  "supported",
  "candidate",
  "retry",
];
export function tone(state: string) {
  if (settled.includes(state)) return "good";
  if (unsettled.includes(state)) return "warn";
  return ["failed", "access_denied"].includes(state) ? "bad" : "";
}

/** One ring for every state, drawn so that it also reads without colour. */
export function StateIcon({ state }: { state: string }) {
  let inside: ReactNode;
  if (state === "verified")
    return (
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="8" cy="8" r="7" fill="currentColor" />
        <path
          d="m5 8.2 2.1 2.1L11.1 6"
          fill="none"
          stroke="var(--sheet)"
          strokeWidth="1.7"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    );
  if (state === "reopened")
    return (
      <svg
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        <path d="M2.4 4.9A6.3 6.3 0 1 1 1.7 8M2 1.9v3.2h3.2" />
        <circle cx="8" cy="8" r="2" fill="currentColor" stroke="none" />
      </svg>
    );
  if (settled.includes(state)) inside = <path d="m5.2 8.2 2 2 3.6-4" />;
  else if (["in_progress", "running"].includes(state))
    inside = (
      <path d="M8 4.4a3.6 3.6 0 0 1 0 7.2Z" fill="currentColor" stroke="none" />
    );
  else if (state === "pending_verification")
    inside = (
      <path
        d="M8 4.4A3.6 3.6 0 1 1 4.4 8H8Z"
        fill="currentColor"
        stroke="none"
      />
    );
  else if (["deferred", "retry"].includes(state))
    inside = <path d="M8 4.8V8l2 1.3" />;
  else if (["withdrawn", "superseded", "cancelled"].includes(state))
    inside = <path d="m3.8 12.2 8.4-8.4" />;
  else if (["failed", "affected", "access_denied"].includes(state))
    inside = <path d="M8 4.8v3.6M8 11v.1" />;
  else if (unsettled.includes(state))
    inside = (
      <path d="M6.4 6.4c.2-2.2 3.4-2.1 3.3 0-.1 1.2-1.7 1.3-1.7 2.5M8 11.2v.1" />
    );
  else
    inside = <circle cx="8" cy="8" r="2.3" fill="currentColor" stroke="none" />;
  return (
    <svg
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <circle cx="8" cy="8" r="6.3" />
      {inside}
    </svg>
  );
}
export function Badge({
  state,
  children,
}: {
  state: string;
  children?: ReactNode;
}) {
  const { t } = useUI();
  return (
    <span className={"badge " + tone(state)}>
      <StateIcon state={state} />
      {children ?? labels(t)[state] ?? state}
    </span>
  );
}
/** P0 stands out, P1 is warm, the rest wait quietly. */
export const urgency: Readonly<Record<string, string>> = {
  P0: "p0",
  P1: "p1",
  P2: "",
  P3: "",
  review: "ask",
  review_first: "p1",
  clear: "done",
};
export function Priority({ value }: { value: string }) {
  const { t } = useUI();
  return (
    <span className={"priority " + (urgency[value] ?? "")}>
      {labels(t)[value] ?? value}
    </span>
  );
}
export const platform = (s: string) =>
  ({
    macos: "macOS",
    windows: "Windows",
    linux: "Linux",
    ios: "iOS",
    android: "Android",
  })[s] ?? s;
export function ruleText(r: Rule, t: T) {
  const scope = [
    r.ecosystem,
    r.package,
    platform(r.platform),
    r.arch,
    r.distro,
    r.branch,
  ]
    .filter(Boolean)
    .join(" · ");
  const lower = r.exclusive_start || !r.introduced ? "(" : "[";
  const higher = r.inclusive_end ? "]" : ")";
  const interval =
    r.introduced || r.end || r.fixed
      ? lower +
        (r.introduced ?? "−∞") +
        ", " +
        (r.end ?? r.fixed ?? "+∞") +
        higher
      : "";
  return [
    scope,
    interval,
    r.same_branch && t("仅同一维护分支", "Same maintenance line only"),
    r.affected?.length > 0 &&
      t("明确包含 ", "Includes ") + r.affected.join(", "),
    r.excluded?.length > 0 && t("排除 ", "Excludes ") + r.excluded.join(", "),
    r.requires?.length > 0 && t("需要 ", "Requires ") + r.requires.join(", "),
    r.fixed && t("修复版 ", "Fixed in ") + r.fixed,
    r.unsupported && t("条件待核实", "Unconfirmed conditions"),
    !interval &&
      !r.affected?.length &&
      t("缺少版本范围", "Missing version range"),
  ]
    .filter(Boolean)
    .join(" · ");
}
export function Version({ value }: { value?: string }) {
  const { t } = useUI();
  return value ? (
    <code>{value}</code>
  ) : (
    <span className="muted">{t("未知", "Unknown")}</span>
  );
}
export function TaskTable({
  tasks,
  onSelect,
}: {
  tasks: Task[];
  onSelect?: (task: Task) => void;
}) {
  const { t } = useUI();
  return (
    <div className="tablewrap">
      <table>
        <thead>
          <tr>
            <th>{t("平台 / 资产", "Platform / Asset")}</th>
            <th>{t("已安装", "Installed")}</th>
            <th>{t("修复版本", "Fixed in")}</th>
            <th>{t("状态", "State")}</th>
          </tr>
        </thead>
        <tbody>
          {tasks.map((row) => (
            <tr key={row.id}>
              <td>
                {onSelect ? (
                  <button className="link" onClick={() => onSelect(row)}>
                    {platform(row.platform) || row.asset}
                  </button>
                ) : (
                  platform(row.platform) || row.asset
                )}
                {row.asset !== row.platform && row.platform && (
                  <small>{row.asset}</small>
                )}
              </td>
              <td>
                <Version value={row.installed} />
              </td>
              <td>
                <Version value={row.fixed} />
              </td>
              <td>
                <Badge state={row.state} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
/** Settings that belong together: what they are beside what can be changed. */
export function Group({
  title,
  note,
  children,
}: {
  title: string;
  note?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="pane group">
      <div className="group-title">
        <h2>{title}</h2>
        {note && <p>{note}</p>}
      </div>
      <div className="stack">{children}</div>
    </section>
  );
}
export function Title({
  title,
  subtitle,
  children,
}: {
  title: string;
  subtitle?: string;
  children?: ReactNode;
}) {
  return (
    <div className="section-title">
      <div>
        <h1>{title}</h1>
        {subtitle && <div className="muted">{subtitle}</div>}
      </div>
      <div className="row wrap">{children}</div>
    </div>
  );
}
