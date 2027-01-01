import { useState } from "react";
import {
  Bell,
  ChartNoAxesCombined,
  CheckCheck,
  ChevronLeft,
  ChevronRight,
} from "lucide-react";
import { Empty, Load, Modal, platform, useData, useUI, errorLabel } from "./ui";
import type { Alert } from "./api";

type Totals = {
  start: string;
  end: string;
  days: number;
  covered: number;
  assessments: number;
  traceable: number;
  alerts: number;
  repeated: number;
  tasks: number;
  unknown: number;
  missing_version: number;
  closures: number;
  missing_duration: number;
  median_seconds?: number | null;
};
type Notice = Alert & { event_id?: string; read: boolean };
declare module "./api" {
  interface Commands {
    metrics: [{ days: number }, Totals];
    inbox: [{ cursor?: string }, { items: Notice[]; next?: string }];
    mark_read: [{ keys: string[] }, number];
  }
}

export function Metrics() {
  const { t } = useUI();
  const [visible, show] = useState(false);
  return (
    <>
      <button onClick={() => show(true)}>
        <ChartNoAxesCombined />
        {t("处置统计", "Outcomes")}
      </button>
      {visible && <Outcomes close={() => show(false)} />}
    </>
  );
}

function Outcomes({ close }: { close: () => void }) {
  const { t, format, call, cycle, home } = useUI();
  const [days, choose] = useState(30);
  const data = useData(() => call("metrics", { days }), [days, cycle]);
  const m = data.data;
  const ratio = (n: number, total: number) =>
    total === 0
      ? "—"
      : new Intl.NumberFormat(home.preferences.locale, {
          style: "percent",
          maximumFractionDigits: 1,
        }).format(n / total);
  function duration(value?: number | null) {
    if (value == null) return "—";
    const h = Math.floor(value / 3600),
      min = Math.floor((value % 3600) / 60);
    if (value < 60) return t(value + " 秒", value + " s");
    return (h ? t(h + " 小时 ", h + " h ") : "") + t(min + " 分", min + " min");
  }
  return (
    <Modal title={t("处置统计", "Outcomes")} close={close}>
      <div className="row between wrap">
        <small>{home.preferences.timezone}</small>
        <select
          className="fit"
          aria-label={t("统计时间窗", "Measurement window")}
          value={days}
          onChange={(e) => choose(Number(e.target.value))}
        >
          {[7, 30, 90, 365].map((n) => (
            <option key={n} value={n}>
              {t("最近 " + n + " 天", "Last " + n + " days")}
            </option>
          ))}
        </select>
      </div>
      {data.loading || !!data.error || !m || m.days !== days ? (
        <Load {...data} />
      ) : (
        <>
          <p className="muted">
            {format(m.start)} — {format(m.end)}
          </p>
          <div className="outcomes">
            <div>
              <div className="row between">
                <h3>{t("重复提醒率", "Duplicate notifications")}</h3>
                <strong>{ratio(m.repeated, m.alerts)}</strong>
              </div>
              <small>
                {m.repeated} / {m.alerts} ·{" "}
                {t(
                  "按任务、渠道、优先级及证据组合核对已入库提醒。",
                  "Same task, channel, priority and evidence set among saved notifications.",
                )}
              </small>
            </div>
            <div>
              <div className="row between">
                <h3>{t("证据可追溯率", "Traceable assessments")}</h3>
                <strong>{ratio(m.traceable, m.assessments)}</strong>
              </div>
              <small>
                {m.traceable} / {m.assessments} ·{" "}
                {t(
                  "公告、清单组件和相关引用在判断时均可查。缺失 ",
                  "Source, inventory record and all citations available at decision time. Missing ",
                )}
                {m.assessments - m.traceable}
              </small>
            </div>
            <div>
              <div className="row between">
                <h3>{t("待核实的未知项", "Unknown applicability")}</h3>
                <strong>
                  {m.unknown} / {m.tasks}
                </strong>
              </div>
              <small>
                {t(
                  "截至窗口末的全部任务，含更早存量。缺版本 ",
                  "All tasks at window end, including older tasks. Missing version ",
                )}
                {m.missing_version}
              </small>
            </div>
            <div>
              <div className="row between">
                <h3>{t("验证关闭用时中位数", "Median time to verify")}</h3>
                <strong>{duration(m.median_seconds)}</strong>
              </div>
              <small>
                {m.closures - m.missing_duration} / {m.closures} ·{" "}
                {t(
                  "从本轮任务开启到首次验证修复。缺少起点 ",
                  "From opening to the first verified fix in each cycle. Missing start ",
                )}
                {m.missing_duration}
              </small>
            </div>
          </div>
          <div className="notice">
            <p>
              {t(
                "有成功同步或导入的时段",
                "Intervals with a successful sync or import",
              )}{" "}
              · {m.covered} / {days}
            </p>
            <small>
              {t(
                "每段为 24 小时，统计不含起点、包含终点。破折号表示无样本。未采集的时段可能存在风险。",
                "Each interval is 24 hours, excluding its start and including its end. A dash means no sample. Gaps can hide risk.",
              )}
            </small>
          </div>
        </>
      )}
    </Modal>
  );
}

export function Alerts({ close }: { close: () => void }) {
  const { home, t, format, call, go, cycle, refresh, asOf } = useUI();
  const [previous, move] = useState<string[]>([]),
    [saving, busy] = useState(false),
    [error, fail] = useState<unknown>();
  const cursor = previous.at(-1);
  const state = useData(
    async () => ({ cursor, ...(await call("inbox", { cursor })) }),
    [cursor, cycle],
  );
  const page = state.data?.cursor === cursor ? state.data : undefined;
  const unseen = page?.items.filter((a) => !a.read).map((a) => a.key) ?? [];
  async function mark(keys: string[], jump?: Notice) {
    if (saving) return;
    busy(true);
    fail(undefined);
    try {
      if (keys.length && !asOf) {
        await call("mark_read", { keys });
        refresh();
      }
      if (jump?.event_id) {
        go("feed", jump.event_id, jump.at);
        close();
      }
    } catch (e) {
      fail(e);
    } finally {
      busy(false);
    }
  }
  return (
    <Modal title={t("提醒记录", "Notifications")} close={close}>
      <div className="row between wrap">
        <span>
          {t("未读", "Unread")} · {home.notifications}{" "}
          {home.preferences.muted ? t("已静音", "Muted") : ""}
        </span>
        {!asOf && (
          <button
            disabled={saving || !unseen.length}
            onClick={() => mark(unseen)}
          >
            <CheckCheck />
            {t("本页标为已读", "Mark page as read")}
          </button>
        )}
      </div>
      <small>
        {t(
          "已读仅改变提醒标记，处置仍需复核。点击记录查看发出时的证据。",
          "Read marks leave tasks unchanged. Open a row for the evidence available at the time.",
        )}
      </small>
      {!!error && (
        <p className="danger" role="alert">
          {errorLabel(t, error)}
        </p>
      )}
      {!page || !!state.error ? (
        <Load {...state} />
      ) : page.items.length ? (
        <>
          {(cursor || page.next) && (
            <div className="row between">
              <button
                disabled={saving || !cursor}
                onClick={() => move(previous.slice(0, -1))}
              >
                <ChevronLeft />
                {t("较新", "Newer")}
              </button>
              <small>{previous.length + 1}</small>
              <button
                disabled={saving || !page.next}
                onClick={() => page.next && move([...previous, page.next])}
              >
                {t("较早", "Older")}
                <ChevronRight />
              </button>
            </div>
          )}
          <div className="scroll inbox" key={cursor ?? "latest"}>
            {page.items.map((a) => (
              <button
                className="list-row"
                key={a.key}
                disabled={saving || !a.event_id}
                onClick={() => mark(a.read ? [] : [a.key], a)}
              >
                <Bell />
                <span>
                  {a.event_id ?? t("缺少事件引用", "Missing event reference")} ·{" "}
                  {platform(a.platform)} · {a.priority}
                  <small>
                    {format(a.at)} ·{" "}
                    {a.channel === "in_app"
                      ? t("应用内", "In app")
                      : t("摘要", "Digest")}
                  </small>
                </span>
                {!a.read && (
                  <span className="badge">{t("未读", "Unread")}</span>
                )}
                <ChevronRight />
              </button>
            ))}
          </div>
        </>
      ) : (
        <Empty title={t("还没有提醒", "No notifications yet")} />
      )}
    </Modal>
  );
}
