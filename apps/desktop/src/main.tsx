import { Alerts } from "./Overview";
import { Restore } from "./Recovery";
import { ArchiveRestore } from "lucide-react";
import { Exchange } from "./Exchange";
import { FolderOutput } from "lucide-react";
import { Graph } from "./Graph";
import { Network } from "lucide-react";
import { Assets, Tasks } from "./Assets";
import { Reports } from "./Reports";
import { Research } from "./Research";
import { Newspaper, Library } from "lucide-react";
import { createRoot } from "react-dom/client";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowRight,
  Plus,
  Play,
  UsersRound,
  ChevronDown,
  Search,
  PanelLeft,
  Bell,
  LayoutDashboard,
  Radio,
  HardDrive,
  ListChecks,
  Settings2,
  CloudOff,
  Cloud,
  Upload,
  Globe2,
  FolderOpen,
  ChevronRight,
  Clock3,
  Languages,
  Database,
  ArrowLeft,
  LockKeyhole,
  X,
  RefreshCw,
} from "lucide-react";
import { connect, type Home, type Workspace, type Failure } from "./api";
import {
  AppContext,
  Modal,
  useData,
  type T,
  type Page,
  type UI,
  useUI,
  Empty,
  Load,
  errorLabel,
} from "./ui";
import { Today, Feed } from "./Feed";
import { ImportBox, SourcePage, Settings } from "./Manage";
import "./style.css";

function Brand() {
  return (
    <span className="brand">
      <svg
        viewBox="0 0 44 44"
        fill="none"
        stroke="currentColor"
        strokeWidth="3.2"
        strokeLinecap="round"
        aria-hidden="true"
      >
        <path d="M38 14A18 18 0 1 1 29 5M32 19A10.5 10.5 0 1 1 23 11.5M22 22L38 6" />
        <circle cx="22" cy="22" r="2.8" fill="currentColor" />
        <circle cx="38" cy="6" r="1.6" fill="currentColor" />
      </svg>
      ARGUS
    </span>
  );
}

function Radar() {
  return (
    <svg viewBox="0 0 490 490" className="radar" aria-hidden="true">
      <defs>
        <radialGradient id="glow">
          <stop stopColor="#28dfbc" stopOpacity=".25" />
          <stop offset="1" stopColor="#1ac9a4" stopOpacity="0" />
        </radialGradient>
        <linearGradient id="sweep" x1=".3" y1=".05" x2=".78" y2=".9">
          <stop stopColor="#48f6c6" stopOpacity="0" />
          <stop offset="1" stopColor="#48f6c6" stopOpacity=".35" />
        </linearGradient>
      </defs>
      <circle cx="245" cy="245" r="240" fill="url(#glow)" />
      <g stroke="#68d7c1" fill="none">
        {[41, 82, 123, 164, 205].map((r, i) => (
          <circle
            key={i}
            cx="245"
            cy="245"
            r={r}
            opacity={i === 4 ? 0.42 : 0.23}
          />
        ))}
        {Array.from({ length: 72 }, (_, i) => (
          <path
            key={i}
            d={i % 6 === 0 ? "M245 26V41" : "M245 33V39"}
            opacity={i % 6 === 0 ? 0.6 : 0.24}
            transform={"rotate(" + i * 5 + " 245 245)"}
          />
        ))}
        {[0, 45, 90, 135].map((i) => (
          <path
            opacity=".26"
            key={i}
            d="M245 40V450"
            strokeDasharray="3 4"
            transform={"rotate(" + i + " 245 245)"}
          />
        ))}
      </g>
      <path d="M245 245L236 40A205 205 0 0 1 425 147Z" fill="url(#sweep)" />
      <path d="M245 245L425 147" stroke="#70f8d1" strokeWidth="1.7" />
      <g fill="#79ffdc">
        {[
          [245, 245],
          [334, 196],
          [152, 148],
          [112, 304],
          [291, 357],
          [369, 275],
          [267, 124],
          [186, 286],
        ].map(([cx, cy], i) => (
          <g key={i}>
            <circle cx={cx} cy={cy} r={i < 2 ? 4 : 2.7} />
            <circle cx={cx} cy={cy} r={i === 1 ? 17 : 8} opacity=".14" />
            {i === 1 && (
              <circle
                cx={cx}
                cy={cy}
                r={25}
                fill="none"
                stroke="#70f8d1"
                opacity=".48"
              />
            )}
          </g>
        ))}
      </g>
    </svg>
  );
}
import { TeamConnect, TeamShell } from "./Team";
import type { Identity } from "./teamApi";
const bootstrap = connect("");
function Launcher({ enter }: { enter: (p: Workspace) => void }) {
  const [identity, signed] = useState<Identity>();
  const [en, setEn] = useState(false),
    [mode, setMode] = useState<"create" | "team" | "restore">(),
    [name, setName] = useState(""),
    [error, setError] = useState<unknown>(),
    [busy, setBusy] = useState(false);
  const profiles = useData(() => bootstrap("list", {}), []);
  const t: T = (zh, e) => (en ? e : zh);
  useEffect(() => {
    document.documentElement.lang = en ? "en" : "zh-CN";
  }, [en]);
  const create = async (demo: boolean) => {
    setBusy(true);
    setError(null);
    try {
      const w = await bootstrap("create", {
        name: demo ? "Demo" : name.trim(),
        demo,
      });
      if (en || demo) {
        const call = connect(w.id);
        const h = await call("home", {});
        const locale = en ? "en" : "zh-CN";
        if (h.preferences.locale !== locale) {
          await call("save_preferences", {
            preferences: { ...h.preferences, locale },
          });
        }
      }
      enter(w);
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  };
  if (identity)
    return (
      <TeamShell
        who={identity}
        t={t}
        locale={() => setEn(!en)}
        brand={<Brand />}
        leave={() => {
          signed(undefined);
          setMode(undefined);
          profiles.retry();
        }}
      />
    );
  return (
    <div className="launcher">
      <div className="welcome">
        <div className="lead">
          <div className="row between">
            <Brand />
            <span className="version">v7.0</span>
          </div>
          <Radar />
          <div className="lead-copy">
            <p className="eyebrow">SECURITY INTELLIGENCE</p>
            <h1>{t("看清每一次变化", "See what changed")}</h1>
            <p>
              {t(
                "追踪安全公告，核对软件版本，用证据确认修复。",
                "Trace advisories, check installed versions and verify each fix with evidence.",
              )}
            </p>
          </div>
        </div>
        <section className="start">
          <div className="right">
            <button className="quiet" onClick={() => setEn(!en)}>
              <Languages />
              {en ? "简体中文" : "English"}
            </button>
          </div>
          <div className="start-content">
            {mode ? (
              <>
                <button
                  className="link"
                  disabled={busy}
                  onClick={() => {
                    setMode(undefined);
                    setError(null);
                  }}
                >
                  <ArrowLeft />
                  {t("返回", "Back")}
                </button>
                <h1>
                  {mode === "team"
                    ? t("连接团队", "Connect to team")
                    : mode === "restore"
                      ? t("从备份恢复", "Restore from backup")
                      : t("创建本地工作区", "Create a local workspace")}
                </h1>
                {mode === "create" ? (
                  <form
                    onSubmit={(e) => {
                      e.preventDefault();
                      void create(false);
                    }}
                    className="stack"
                  >
                    <label>
                      {t("工作区名称", "Workspace name")}
                      <input
                        required
                        autoFocus
                        maxLength={64}
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        placeholder={t(
                          "例如，个人项目",
                          "e.g. Personal projects",
                        )}
                      />
                    </label>
                    <p className="muted">
                      {t(
                        "每个工作区独立保存数据。默认使用墨尔本时区，联网和模型均关闭。",
                        "Separate local database. Starts offline with Melbourne time and models disabled.",
                      )}
                    </p>
                    <button className="primary" disabled={busy || !name.trim()}>
                      {t("创建并进入", "Create and open")}
                      <ArrowRight />
                    </button>
                  </form>
                ) : mode === "restore" ? (
                  <Restore t={t} enter={enter} busy={busy} setBusy={setBusy} />
                ) : (
                  <TeamConnect
                    t={t}
                    enter={signed}
                    busy={busy}
                    setBusy={setBusy}
                  />
                )}
              </>
            ) : (
              <>
                <h1>{t("选择工作区", "Choose a workspace")}</h1>
                <p className="muted">
                  {t(
                    "从本机资料开始，或先体验一次公告回放。",
                    "Start with local data or explore an advisory replay.",
                  )}
                </p>
                {profiles.loading ? (
                  <p role="status">…</p>
                ) : profiles.error ? (
                  <button onClick={profiles.retry}>
                    <RefreshCw />
                    {t("重试", "Retry")}
                  </button>
                ) : (
                  <div className="choices">
                    {profiles.data
                      ?.filter((p) => !p.demo)
                      .map((p) => (
                        <button key={p.id} onClick={() => enter(p)}>
                          <FolderOpen />
                          <span>
                            {p.name}
                            <small>{t("本地工作区", "Local workspace")}</small>
                          </span>
                          <ChevronRight />
                        </button>
                      ))}
                    <button
                      className="featured"
                      disabled={busy}
                      onClick={() => void create(true)}
                    >
                      <Play />
                      <span>
                        {t("体验演示", "Explore demo")}
                        <small>
                          {t(
                            "回放 SC-042 从发布到修复的过程",
                            "Replay SC-042 from disclosure to verification",
                          )}
                        </small>
                      </span>
                      <ArrowRight />
                    </button>
                    <button onClick={() => setMode("create")}>
                      <Plus />
                      <span>
                        {t("创建本地工作区", "Create a local workspace")}
                        <small>
                          {t(
                            "独立数据库，离线可用",
                            "Private local database, works offline",
                          )}
                        </small>
                      </span>
                      <ChevronRight />
                    </button>
                    <button onClick={() => setMode("team")}>
                      <UsersRound />
                      <span>
                        {t("连接团队", "Connect to team")}
                        <small>
                          {t(
                            "通过自托管服务登录",
                            "Sign in to a self-hosted server",
                          )}
                        </small>
                      </span>
                      <ChevronRight />
                    </button>
                  </div>
                )}
                <button
                  className="link"
                  disabled={busy}
                  onClick={() => setMode("restore")}
                >
                  <ArchiveRestore />
                  {t("从备份恢复", "Restore from backup")}
                </button>
              </>
            )}
            {error != null && (
              <p className="danger" role="alert">
                {errorLabel(t, error)}
              </p>
            )}
          </div>
          <p className="foot">
            <LockKeyhole />
            {t(
              "本地模式无需账号或 API 密钥",
              "No account or API key needed for local use",
            )}
          </p>
        </section>
      </div>
    </div>
  );
}

function SearchBox({ close }: { close: () => void }) {
  const { call, t, go, asOf } = useUI();
  const [q, setQ] = useState(""),
    [index, focus] = useState(0);
  const results = useData(
    () => call("events", { query: { q, limit: 12 } }, asOf),
    [q, asOf],
  );
  const matches = results.data?.items ?? [];
  function select(id: string) {
    close();
    go("feed", id, asOf);
  }
  return (
    <Modal title={t("快速搜索", "Quick search")} close={close}>
      <div
        className="stack"
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            focus((x) =>
              Math.max(
                0,
                Math.min(
                  matches.length - 1,
                  x + (e.key === "ArrowDown" ? 1 : -1),
                ),
              ),
            );
          }
          if (
            e.key === "Enter" &&
            matches[index] &&
            e.target instanceof HTMLInputElement
          )
            select(matches[index].id);
        }}
      >
        <input
          autoFocus
          placeholder={t(
            "输入公告编号、产品或关键词",
            "Advisory, product or keyword",
          )}
          value={q}
          onChange={(e) => {
            setQ(e.target.value);
            focus(0);
          }}
        />
        {results.error ? (
          <Load {...results} />
        ) : (
          matches.map((item, i) => (
            <button
              className={"list-row " + (index === i ? "active" : "")}
              key={item.id}
              onClick={() => select(item.id)}
            >
              <span>
                {item.title}
                <small>{item.id}</small>
              </span>
              <ArrowRight />
            </button>
          ))
        )}
        {!matches.length && !results.loading && (
          <Empty search title={t("未找到相关公告", "No matching advisories")} />
        )}
      </div>
    </Modal>
  );
}
const icons = {
  exchange: FolderOutput,
  reports: Newspaper,
  research: Library,
  graph: Network,
  assets: HardDrive,
  tasks: ListChecks,
  today: LayoutDashboard,
  feed: Radio,
  sources: Globe2,
  settings: Settings2,
};
function Shell({ profile, leave }: { profile: Workspace; leave: () => void }) {
  const call = useMemo(() => connect(profile.id), [profile.id]);
  const [home, setHome] = useState<Home>(),
    [bootError, bootFail] = useState<unknown>(),
    [cycle, bump] = useState(0);
  const [page, setPage] = useState<Page>(profile.demo ? "feed" : "today"),
    [selected, select] = useState<string>(),
    [asOf, setTime] = useState<string>();
  const [overlay, show] = useState<"import" | "search" | "alerts">(),
    [formatId, setFormatId] = useState("stream"),
    [mobile, setMobile] = useState(false);
  const [toast, message] = useState(""),
    [bad, setBad] = useState(false),
    first = useRef(true);
  const t: T = (zh, en) => (home?.preferences.locale === "en" ? en : zh);
  function notify(s: string) {
    setBad(false);
    message(s);
  }
  function fail(e: unknown) {
    if ((e as Failure)?.code === "cancelled") return;
    setBad(true);
    message(errorLabel(t, e));
  }
  useEffect(() => {
    let current = true;
    bootFail(null);
    call("home", {})
      .then((h) => {
        if (!current) return;
        setHome(h);
        if (first.current && h.demo) {
          const initial = h.changes.find(
            (c) => c.task.state === "reopened",
          )?.task;
          if (initial) {
            select(initial.event_id);
            setTime(initial.updated_at);
          }
        }
        first.current = false;
      })
      .catch((e) => {
        if (current) bootFail(e);
      });
    return () => {
      current = false;
    };
  }, [call, cycle]);
  useEffect(() => {
    if (!home || home.demo || asOf) return;
    let active = true;
    let pending = false;
    const check = async () => {
      if (pending || document.hidden || document.querySelector("dialog[open]"))
        return;
      pending = true;
      try {
        const mark = await call("change_marker", {});
        if (active && mark !== home.marker) bump((i) => i + 1);
      } catch (e) {
        if (active) bootFail(e);
      } finally {
        pending = false;
      }
    };
    const timer = setInterval(check, 15000);
    document.addEventListener("visibilitychange", check);
    return () => {
      active = false;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", check);
    };
  }, [home, call, asOf]);
  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => message(""), 6000);
    return () => clearTimeout(timer);
  }, [toast]);
  useEffect(() => {
    const p = home?.preferences;
    if (!p) return;
    const doc = document.documentElement;
    doc.dataset.theme = p.theme;
    doc.dataset.motion = p.reduced_motion ? "off" : "on";
    doc.lang = p.locale;
    return () => {
      delete doc.dataset.theme;
      delete doc.dataset.motion;
    };
  }, [home?.preferences]);
  useEffect(() => {
    const fn = (e: KeyboardEvent) => {
      if (
        (e.ctrlKey || e.metaKey) &&
        e.key.toLowerCase() === "k" &&
        !document.querySelector("dialog[open]")
      ) {
        e.preventDefault();
        show("search");
      }
      if (e.key === "Escape" && !document.querySelector("dialog[open]")) {
        setMobile(false);
        if (selected) {
          select(undefined);
          setTime(undefined);
        }
      }
    };
    window.addEventListener("keydown", fn);
    return () => window.removeEventListener("keydown", fn);
  }, [selected]);
  // Keep both display formats for this workspace until its locale or zone changes.
  const locale = home?.preferences.locale;
  const timeZone = home?.preferences.timezone;
  const format = useMemo<UI["format"]>(() => {
    if (!locale || !timeZone) return () => "—";
    const options: Intl.DateTimeFormatOptions = {
      timeZone,
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
      hourCycle: "h23",
    };
    let brief: Intl.DateTimeFormat | undefined;
    let complete: Intl.DateTimeFormat | undefined;
    try {
      brief = new Intl.DateTimeFormat(locale, options);
      complete = new Intl.DateTimeFormat(locale, {
        ...options,
        year: "numeric",
        timeZoneName: "shortOffset",
      });
    } catch (error) {
      // A WebView can have older time zone data than the workspace. Keep
      // absolute times unambiguous and leave the settings page accessible.
      if (!(error instanceof RangeError)) throw error;
    }
    return (value, short = false) => {
      if (value == null) return "—";
      const d = new Date(typeof value === "number" ? value / 1000 : value);
      if (isNaN(d.getTime())) return "—";
      return (short ? brief : complete)?.format(d) ?? d.toISOString();
    };
  }, [locale, timeZone]);
  if (!home)
    return (
      <div className="placeholder">
        {bootError ? (
          <>
            <p>{errorLabel(t, bootError)}</p>
            <button onClick={() => bump((x) => x + 1)}>
              {t("重试", "Retry")}
            </button>
            <button onClick={leave}>{t("返回", "Back")}</button>
          </>
        ) : (
          <Brand />
        )}
      </div>
    );
  const prefs = home.preferences;
  const go: UI["go"] = (next, id, at) => {
    setMobile(false);
    setPage(next);
    select(id);
    setTime(at);
  };
  const ui: UI = {
    leave,
    workspaceName: profile.name,
    home,
    call,
    t,
    format,
    cycle,
    refresh: () => bump((i) => i + 1),
    go,
    selected,
    asOf,
    setTime,
    openImport: (f = "stream") => {
      if (asOf) {
        fail({ code: "read_only" });
        return;
      }
      setFormatId(f);
      show("import");
    },
    notify,
    fail,
  };
  const nav = {
    exchange: t("文件交接", "Exchange"),
    research: t("研究中心", "Research"),
    reports: t("安全简报", "Reports"),
    graph: t("证据图谱", "Evidence graph"),
    assets: t("资产清单", "Inventory"),
    tasks: t("处置任务", "Tasks"),
    today: t("今日概览", "Today"),
    feed: t("情报流", "Intelligence"),
    sources: t("数据源", "Sources"),
    settings: t("设置与诊断", "Settings"),
  };
  const link = (name: keyof typeof nav) => {
    const Icon = icons[name];
    return (
      <button
        key={name}
        onClick={() => go(name)}
        aria-current={page === name ? "page" : undefined}
      >
        <Icon />
        {nav[name]}
        {!asOf && name === "feed" && <small>{home.events}</small>}
        {!asOf && name === "tasks" && <small>{home.open}</small>}
      </button>
    );
  };
  return (
    <AppContext.Provider value={ui}>
      <div className="shell">
        <header>
          <button
            className="icon hamburger"
            onClick={() => setMobile(!mobile)}
            aria-label={t("导航", "Navigation")}
          >
            <PanelLeft />
          </button>
          <Brand />
          <button
            onClick={leave}
            className="workspace"
            title={t("切换工作区", "Switch workspace")}
          >
            <span>
              {profile.demo ? t("演示工作区", "Demo workspace") : profile.name}
            </span>
            <ChevronDown />
          </button>
          <button className="global-search" onClick={() => show("search")}>
            <Search />
            <span>
              {t("搜索公告、产品或编号", "Search advisories or products")}
            </span>
            <kbd>{navigator.platform.includes("Mac") ? "⌘" : "Ctrl"} K</kbd>
          </button>
          <div className="row header-tools">
            {profile.demo && (
              <span className="demo-tag">{t("模拟数据", "Demo data")}</span>
            )}
            <button
              className="icon"
              title={t("提醒记录", "Notifications")}
              aria-label={t("提醒记录", "Notifications")}
              onClick={() => show("alerts")}
            >
              <Bell />
              {home.notifications > 0 && !prefs.muted && <i />}
            </button>
            <button
              className="avatar"
              onClick={leave}
              aria-label={t("切换工作区", "Switch workspace")}
            >
              {profile.demo ? "D" : profile.name.slice(0, 1).toUpperCase()}
            </button>
          </div>
        </header>
        {mobile && <div className="scrim" onClick={() => setMobile(false)} />}
        <aside className={"sidebar " + (mobile ? "reveal" : "")}>
          <nav>
            <p>{t("工作区", "Workspace")}</p>
            {link("today")}
            {link("feed")}
            {link("assets")}
            {link("tasks")}
            {link("graph")}
            {link("research")}
            {link("reports")}
            {link("exchange")}
            <p>{t("管理", "Manage")}</p>
            {link("sources")}
            {link("settings")}
          </nav>
          <div className="sidefoot">
            <button
              className="quiet"
              disabled={!!asOf}
              onClick={() => ui.openImport()}
            >
              <Upload />
              {t("导入资料", "Import data")}
            </button>
            <div className="mode">
              {prefs.online ? <Cloud /> : <CloudOff />}
              <span>
                {prefs.online
                  ? t("允许联网", "Network enabled")
                  : t("离线模式", "Offline mode")}
                <small>{prefs.timezone}</small>
              </span>
            </div>
          </div>
        </aside>
        <main>
          {bootError != null && <Load error={bootError} retry={ui.refresh} />}
          {asOf && (
            <section className="history-banner">
              <Clock3 />
              <span>
                {t("只读回放", "Read-only replay")} · {format(asOf)}
              </span>
              <button onClick={() => setTime(undefined)}>
                {t("返回最新", "Back to latest")}
              </button>
            </section>
          )}
          {page === "today" && <Today />}
          {page === "feed" && <Feed />}
          {page === "assets" && <Assets />}
          {page === "tasks" && <Tasks />}
          {page === "graph" && <Graph />}
          {page === "research" && <Research />}
          {page === "exchange" && <Exchange />}
          {page === "reports" && <Reports />}
          {page === "sources" && <SourcePage />}
          {page === "settings" && <Settings />}
        </main>
        {overlay === "import" && (
          <ImportBox initial={formatId} close={() => show(undefined)} />
        )}
        {overlay === "search" && <SearchBox close={() => show(undefined)} />}
        {overlay === "alerts" && <Alerts close={() => show(undefined)} />}
        {toast && (
          <div className={"toast " + (bad ? "danger" : "")} role="status">
            {toast}
            <button
              className="icon"
              onClick={() => message("")}
              aria-label="Close"
            >
              <X />
            </button>
          </div>
        )}
      </div>
    </AppContext.Provider>
  );
}
function App() {
  const [profile, enter] = useState<Workspace>();
  return profile ? (
    <Shell key={profile.id} profile={profile} leave={() => enter(undefined)} />
  ) : (
    <Launcher enter={enter} />
  );
}
createRoot(document.getElementById("root")!).render(<App />);
