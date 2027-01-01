import { useState } from "react";
import {
  ArrowUpRight,
  ChevronLeft,
  ChevronRight,
  Download,
  Newspaper,
} from "lucide-react";
import { ExportReport } from "./Publication";
import { Empty, Load, Title, useData, useUI } from "./ui";
export type Kind = "daily" | "weekly" | "monthly";
export type Report = {
  id: string;
  at: string;
  digest: string;
  revision: number;
  body: {
    title: string;
    period: {
      kind: Kind;
      key: string;
      stage: string;
      zone: string;
      locale: string;
      start: string;
      cutoff: string;
      due: string;
    };
    sections: { heading: string; lines: string[]; refs: string[] }[];
    sources: {
      reference: string;
      event_id: string;
      title: string;
      source: string;
      url?: string;
      observed_at: string;
      allowed: boolean;
    }[];
    new_events: number;
    changed: number;
    open: number;
    gaps: string[];
  };
};
type ReportEntry = Pick<Report, "id" | "revision"> & {
  title: string;
  key: string;
  stage: string;
};
type Index = { items: ReportEntry[]; next?: string };
declare module "./api" {
  interface Commands {
    report_index: [{ cursor?: string }, Index];
    report: [{ id: string }, Report];
    generate: [{ kind: Kind; at?: string }, Report];
  }
}
export function useReportIndex(enabled = true) {
  const { call, cycle, t } = useUI();
  const [history, move] = useState<string[]>([]);
  const cursor = history.at(-1);
  const result = useData(
    async () => ({
      cursor,
      page: enabled
        ? await call("report_index", { cursor })
        : { items: [], next: undefined },
    }),
    [cycle, cursor, enabled],
  );
  const page = result.data?.cursor === cursor ? result.data?.page : undefined;
  function pager(reset: () => void) {
    const next = page?.next;
    if (!next && !cursor) return null;
    return (
      <div className="row report-pager">
        <button
          aria-label={t("较新简报", "Newer reports")}
          title={t("较新简报", "Newer reports")}
          disabled={!cursor || result.loading}
          onClick={() => {
            reset();
            move(history.slice(0, -1));
          }}
        >
          <ChevronLeft />
        </button>
        <small>
          {t(
            "第 " + (history.length + 1) + " 页",
            "Page " + (history.length + 1),
          )}
        </small>
        <button
          aria-label={t("较早简报", "Older reports")}
          title={t("较早简报", "Older reports")}
          disabled={!next || result.loading}
          onClick={() => {
            if (next) {
              reset();
              move([...history, next]);
            }
          }}
        >
          <ChevronRight />
        </button>
      </div>
    );
  }
  return { ...result, data: page, pager, first: () => move([]) };
}

export function Reports() {
  const { t, call, refresh, format, notify, fail, home, go, selected } =
    useUI();
  const list = useReportIndex();
  const [exporting, show] = useState(false);
  const [id, select] = useState<string | undefined>(selected),
    [kind, setKind] = useState<Kind>("daily"),
    [at, setAt] = useState(""),
    [busy, wait] = useState(false);
  const chosen = id ?? list.data?.items[0]?.id;
  const full = useData(
    async () => (chosen ? call("report", { id: chosen }) : undefined),
    [chosen],
  );
  const r = full.data?.id === chosen ? full.data : undefined;
  async function generate() {
    wait(true);
    try {
      if (at && !/(Z|[+-]\d\d:\d\d)$/.test(at)) throw { code: "invalid_time" };
      const report = await call("generate", { kind, at: at || undefined });
      list.first();
      select(report.id);
      refresh();
      notify(t("已打开简报", "Report opened"));
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  return (
    <section className="scroll padded">
      <Title
        title={t("安全简报", "Reports")}
        subtitle={
          home.preferences.timezone +
          " · " +
          t("应用下次启动补发", "Catch up at next launch")
        }
      />
      <div className="columns generator">
        <label>
          {t("报告类型", "Report type")}
          <select
            value={kind}
            onChange={(e) => setKind(e.target.value as Kind)}
          >
            <option value="daily">
              {t("每日简报", "Daily brief")} · 08:00
            </option>
            <option value="weekly">
              {t("研究周报 · 周五", "Research · Friday")} 09:00
            </option>
            <option value="monthly">
              {t("月报 · 月末草稿 / 次月定稿", "Month · draft / final")} 20:00 /
              00:10
            </option>
          </select>
        </label>
        <label>
          {t("截至时刻（带时区，可选）", "As of (include offset, optional)")}
          <input
            placeholder={home.now}
            value={at}
            onChange={(e) => setAt(e.target.value)}
          />
        </label>
        <button className="primary" disabled={busy} onClick={generate}>
          <Newspaper />
          {t("生成简报", "Generate")}
        </button>
      </div>
      {!list.data || !!list.error ? (
        <Load {...list} />
      ) : !chosen ? (
        <Empty title={t("还没有简报", "No reports yet")}>
          <p>
            {t(
              "生成最近到期的一期。相同内容重新生成时复用原件。",
              "Generate the latest due period. Identical reports are reused.",
            )}
          </p>
        </Empty>
      ) : (
        <div className="report-layout">
          <section className="archive">
            <div className="row between">
              <h2>{t("历史归档", "Archive")}</h2>
              {list.pager(() => select(undefined))}
            </div>
            <div className="report-index scroll" key={list.data.items[0]?.id}>
              {list.data.items.map((x) => (
                <button
                  className={"list-row " + (chosen === x.id ? "active" : "")}
                  aria-current={chosen === x.id}
                  key={x.id}
                  onClick={() => select(x.id)}
                >
                  <span>
                    {x.title}
                    <small>
                      {x.key.split("/")[1]} · v{x.revision}{" "}
                      {x.stage === "draft" ? t("草稿", "Draft") : ""}
                    </small>
                  </span>
                </button>
              ))}
            </div>
          </section>
          {!r ? (
            <Load {...full} />
          ) : (
            <article key={r.id} className="report">
              <div className="row between wrap">
                <small>
                  {format(r.at)} · {r.body.period.key} · v{r.revision}
                </small>
                <button onClick={() => show(true)}>
                  <Download />
                  {t("导出公开版", "Export public copy")}
                </button>
              </div>
              <h1>{r.body.title}</h1>
              {exporting && (
                <ExportReport key={r.id} id={r.id} close={() => show(false)} />
              )}
              {r.body.gaps.length > 0 && (
                <details>
                  <summary>
                    {t("缺失日期", "Missing dates")} · {r.body.gaps.length}
                  </summary>
                  <small>{r.body.gaps.join(", ")}</small>
                </details>
              )}
              {r.body.sections.map((s, i) => (
                <section key={i}>
                  <h3>{s.heading}</h3>
                  {s.lines.map((line, i) => (
                    <p key={i}>{line}</p>
                  ))}
                  {s.refs.map((ref) => (
                    <small key={ref} className="ref">
                      [{ref}]
                    </small>
                  ))}
                </section>
              ))}
              <section className="sources">
                <h3>{t("资料来源", "Sources")}</h3>
                {r.body.sources.map((s) => (
                  <div key={s.reference}>
                    <button
                      className="link"
                      onClick={() => go("feed", s.event_id, s.observed_at)}
                    >
                      {s.title} <ArrowUpRight />
                    </button>
                    <small>
                      {s.source} · <span className="ref">{s.reference}</span> ·{" "}
                      {format(s.observed_at)}
                    </small>
                    <small>{s.url}</small>
                  </div>
                ))}
              </section>
              <small className="break">SHA-256 · {r.digest}</small>
            </article>
          )}
        </div>
      )}
    </section>
  );
}
