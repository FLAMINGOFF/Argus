import { useState, useEffect, useRef, type ReactNode } from "react";
import {
  Building2,
  Check,
  ChevronRight,
  ChevronsUpDown,
  Languages,
  ListChecks,
  LoaderCircle,
  LogIn,
  LogOut,
  Newspaper,
  PanelLeft,
  Radio,
  RefreshCw,
  ScrollText,
  Server,
  UsersRound,
  X,
} from "lucide-react";
import { Tail } from "./Brand";
import { errorLabel, Modal, useData, useNavigationDrawer, type T } from "./ui";
import {
  type Identity,
  type Space,
  type List,
  type TeamPage,
  type TeamContextValue,
  TeamContext,
  roleName,
  transport,
} from "./teamApi";
import { TeamEvents, TeamTasks, TeamReports } from "./TeamReview";
import { Members, TeamSources, TeamAudit } from "./TeamAdmin";

type Challenge = {
  ticket: string;
  issuer: string;
  server: string;
  authorization_origin: string;
};
export function TeamConnect({
  t,
  enter,
  busy,
  setBusy,
}: {
  t: T;
  enter: (identity: Identity) => void;
  busy: boolean;
  setBusy: (b: boolean) => void;
}) {
  const [server, edit] = useState(""),
    [challenge, confirm] = useState<Challenge>(),
    [error, fail] = useState<unknown>();
  const current = useRef<string | undefined>(undefined);
  function cancel() {
    const ticket = current.current;
    current.current = undefined;
    if (ticket) void transport("cancel", { ticket }).catch(() => {});
    confirm(undefined);
  }
  useEffect(
    () => () => {
      const ticket = current.current;
      if (ticket) void transport("cancel", { ticket }).catch(() => {});
    },
    [],
  );
  async function proceed() {
    if (busy) return;
    setBusy(true);
    fail(null);
    try {
      if (!challenge) {
        const result = await transport<Challenge>("begin", {
          server: server.trim(),
        });
        current.current = result.ticket;
        confirm(result);
      } else {
        const response = await transport<Identity>("login", {
          ticket: challenge.ticket,
        });
        current.current = undefined;
        enter(response);
      }
    } catch (e) {
      fail(e);
      confirm(undefined);
      current.current = undefined;
    } finally {
      setBusy(false);
    }
  }
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault();
        void proceed();
      }}
    >
      {challenge ? (
        <>
          <div className="notice domains">
            <b>{t("请核对登录地址", "Check the sign-in domains")}</b>
            <dl>
              <dt>{t("团队服务器", "Team server")}</dt>
              <dd>{challenge.server}</dd>
              <dt>{t("身份签发方", "Identity provider")}</dt>
              <dd>{challenge.issuer}</dd>
              <dt>{t("系统浏览器将打开", "Browser will open")}</dt>
              <dd>{challenge.authorization_origin}</dd>
            </dl>
          </div>
          <p className="muted">
            {t(
              "仅登录你信任的团队。浏览器授权期间临时启用本机回调，完成后关闭。",
              "Sign in only to a trusted team. A temporary loopback listener closes after browser authorization.",
            )}
          </p>
        </>
      ) : (
        <>
          <label>
            {t("团队服务地址", "Team service URL")}
            <input
              autoFocus
              autoComplete="off"
              type="url"
              required
              disabled={busy}
              value={server}
              onChange={(e) => edit(e.target.value)}
              placeholder="https://argus.example.org"
            />
          </label>
          <p className="muted">
            {t(
              "请输入管理员提供的 HTTPS 地址。个人工作区、凭据和笔记不会随登录上传。",
              "Use the HTTPS address from your administrator. Sign-in keeps personal workspaces, credentials and notes on this device.",
            )}
          </p>
        </>
      )}
      {error != null && (
        <p className="danger" role="alert">
          {errorLabel(t, error)}
        </p>
      )}
      <button className="primary" disabled={busy || !server.trim()}>
        {challenge ? <LogIn /> : <Server />}
        {challenge
          ? busy
            ? t("等待浏览器授权…", "Waiting for sign-in…")
            : t("在浏览器登录", "Sign in with browser")
          : t("检查服务器", "Check server")}
      </button>
      {challenge && (
        <button type="button" className="quiet" onClick={cancel}>
          {t("取消登录", "Cancel sign-in")}
        </button>
      )}
    </form>
  );
}
type Props = {
  who: Identity;
  t: T;
  brand: ReactNode;
  leave: () => void;
  locale: () => void;
};
export function TeamShell(props: Props) {
  const { who, t, leave, brand } = props;
  const [chosen, set] = useState(""),
    [tick, bump] = useState(0),
    [closing, close] = useState(false),
    [loggedOut, localOnly] = useState(false);
  const spaces = useData(() => transport<List<Space>>("workspaces"), [tick]);
  useEffect(() => {
    const verify = () => bump((v) => v + 1);
    const timer = setInterval(verify, 30000);
    window.addEventListener("focus", verify);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", verify);
    };
  }, []);
  async function logout() {
    if (closing) return;
    close(true);
    try {
      await transport("logout");
      leave();
    } catch {
      localOnly(true);
      close(false);
    }
  }
  const available = spaces.data?.items ?? [];
  const current =
    available.find((s) => s.id === chosen) ??
    (available.length === 1 ? available[0] : undefined);
  if (loggedOut || spaces.error || !current)
    return (
      <div className="launcher">
        <Tail />
        <section className="team-select">
          <div className="row between">
            {brand}
            <span className="tag">{t("团队", "Team")}</span>
          </div>
          <div className="start-content">
            <h1>
              {loggedOut
                ? t("已在本机退出", "Signed out locally")
                : t("选择团队工作区", "Choose a team workspace")}
            </h1>
            {loggedOut ? (
              <>
                <p>
                  {t(
                    "无法确认服务器是否终止了会话。请联系管理员，或等待此时刻后再登录。",
                    "The server could not confirm session termination. Contact the administrator or wait until expiry.",
                  )}{" "}
                  {who.expires_at}
                </p>
                <button onClick={leave}>{t("返回", "Back")}</button>
              </>
            ) : (
              <>
                <p className="muted break">
                  {who.server} · {who.subject}
                </p>
                {spaces.error ? (
                  <p className="danger" role="alert">
                    {errorLabel(t, spaces.error)}
                  </p>
                ) : (
                  <div className="choices">
                    {available.map((s) => (
                      <button key={s.id} onClick={() => set(s.id)}>
                        <UsersRound />
                        <span>
                          {s.name}
                          <small>
                            {roleName(t, s)} · {s.id.slice(0, 8)}
                          </small>
                        </span>
                        <ChevronRight />
                      </button>
                    ))}
                    {!spaces.data && <LoaderCircle className="spin" />}
                  </div>
                )}
                {!spaces.error && !available.length && !spaces.loading && (
                  <p>
                    {t("目前没有工作区访问权限。", "No accessible workspaces.")}
                  </p>
                )}
                <div className="row between">
                  <button
                    className="link"
                    disabled={closing}
                    onClick={() => void logout()}
                  >
                    <LogOut />
                    {t("退出团队", "Sign out")}
                  </button>
                  <button
                    className="link"
                    onClick={spaces.retry}
                    disabled={spaces.loading}
                  >
                    <RefreshCw />
                    {t("刷新", "Refresh")}
                  </button>
                </div>
              </>
            )}
          </div>
        </section>
      </div>
    );
  return (
    <Board
      key={JSON.stringify(current)}
      {...props}
      space={current}
      others={available}
      choose={set}
      logout={logout}
      check={spaces.retry}
    />
  );
}
function Board({
  who,
  space,
  t,
  brand,
  locale,
  others,
  choose,
  logout,
  check,
}: Props & {
  space: Space;
  others: Space[];
  choose: (id: string) => void;
  logout: () => void;
  check: () => void;
}) {
  const [page, setPage] = useState<TeamPage>("events"),
    [selected, select] = useState<string>(),
    [cycle, bump] = useState(0),
    [switching, show] = useState(false),
    [message, setMessage] = useState("");
  const {
    open: mobile,
    setOpen: menu,
    trigger,
    sidebar,
  } = useNavigationDrawer();
  useEffect(() => {
    if (message) {
      const timeout = setTimeout(() => setMessage(""), 5000);
      return () => clearTimeout(timeout);
    }
  }, [message]);
  const api: TeamContextValue["api"] = async (
    action,
    payload = {},
    id = "",
    rid,
  ) => {
    try {
      return await transport(
        "api",
        { action, payload, id, team: space.id },
        rid,
      );
    } catch (e) {
      if (
        ["login_required", "access_denied"].includes(
          (e as { code?: string })?.code ?? "",
        )
      )
        check();
      throw e;
    }
  };
  const refresh = () => {
    bump((v) => v + 1);
    check();
  };
  const go: TeamContextValue["go"] = (next, id) => {
    select(id);
    setPage(next);
    menu(false);
  };
  const ctx: TeamContextValue = {
    t,
    who,
    space,
    api,
    refresh,
    go,
    selected,
    cycle,
    canWrite: space.role !== "reader",
    notify: setMessage,
    format: (stamp) =>
      stamp
        ? new Date(stamp).toLocaleString(t("zh-CN", "en-AU"), {
            hourCycle: "h23",
          })
        : "—",
  };
  const nav = [
    ["events", Radio, t("团队情报", "Intelligence")],
    ["tasks", ListChecks, t("任务复核", "Task review")],
    ["reports", Newspaper, t("脱敏简报", "Reports")],
    ["sources", Server, t("来源与作业", "Sources and jobs")],
    ["members", UsersRound, t("成员与预算", "Members and budget")],
    ["audit", ScrollText, t("审计记录", "Audit log")],
  ] as const;
  return (
    <TeamContext.Provider value={ctx}>
      <div className="shell team-shell">
        <header>
          <button
            className="icon hamburger"
            ref={trigger}
            aria-expanded={mobile}
            onClick={() => menu(!mobile)}
            aria-label={t("导航", "Navigation")}
          >
            <PanelLeft />
          </button>
          {brand}
          <button
            className="workspace"
            aria-label={
              t("切换团队工作区", "Switch team workspace") + " · " + space.name
            }
            onClick={() => show(true)}
          >
            <span>
              {space.name}
              <small>{roleName(t, space)}</small>
            </span>
            <ChevronsUpDown />
          </button>
          <div className="header-tools">
            <button
              className="icon"
              aria-label={t("退出团队", "Sign out")}
              title={t("退出团队", "Sign out")}
              onClick={logout}
            >
              <LogOut />
            </button>
          </div>
        </header>
        {mobile && (
          <button
            className="scrim"
            onClick={() => menu(false)}
            aria-label={t("关闭导航", "Close navigation")}
          />
        )}
        <aside ref={sidebar} className={"sidebar " + (mobile ? "reveal" : "")}>
          <nav>
            <p>{t("团队工作区", "Team workspace")}</p>
            {nav.map(
              ([key, Icon, name]) =>
                (space.admin || !["members", "audit"].includes(key)) && (
                  <button
                    key={key}
                    aria-current={key === page ? "page" : undefined}
                    onClick={() => go(key)}
                  >
                    <Icon />
                    {name}
                  </button>
                ),
            )}
          </nav>
          <div className="sidefoot">
            <div className="columns">
              <button
                aria-label={t("刷新团队", "Refresh team")}
                onClick={refresh}
              >
                <RefreshCw />
                {t("刷新", "Refresh")}
              </button>
              <button onClick={locale}>
                <Languages />
                {t("English", "中文")}
              </button>
            </div>
            <div className="mode">
              <Building2 />
              <span>
                {who.subject}
                <small>{who.server}</small>
              </span>
            </div>
          </div>
        </aside>
        <main key={page + selected} inert={mobile}>
          <section className="scroll padded team-page">
            {page === "events" && <TeamEvents />}
            {page === "tasks" && <TeamTasks />}
            {page === "reports" && <TeamReports />}
            {page === "sources" && <TeamSources />}
            {page === "members" && space.admin && <Members />}
            {page === "audit" && space.admin && <TeamAudit />}
          </section>
        </main>
        {switching && (
          <Modal
            title={t("切换团队工作区", "Switch team workspace")}
            close={() => show(false)}
          >
            <p className="muted break">
              {who.server} · {who.subject}
            </p>
            <div>
              {others.map((s) => (
                <button
                  key={s.id}
                  className="list-row"
                  onClick={() => {
                    show(false);
                    choose(s.id);
                  }}
                >
                  <Building2 />
                  <span>
                    {s.name}
                    <small>
                      {roleName(t, s)} · {s.id.slice(0, 8)}
                    </small>
                  </span>
                  {s.id === space.id && <Check />}
                </button>
              ))}
            </div>
            <small>
              {t("会话到期", "Session ends")} · {ctx.format(who.expires_at)}
            </small>
          </Modal>
        )}
        {message && (
          <div role="status" className="toast">
            {message}
            <button
              className="icon"
              aria-label={t("关闭", "Close")}
              onClick={() => setMessage("")}
            >
              <X />
            </button>
          </div>
        )}
      </div>
    </TeamContext.Provider>
  );
}
