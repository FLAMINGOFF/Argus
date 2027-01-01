import { ExportReport } from "./Publication";
import { Download } from "lucide-react";
import { useState } from "react";
import { CalendarDays, Newspaper, RefreshCw, ArrowUpRight } from "lucide-react";
import { useData, useUI, Load, Empty, Title } from "./ui";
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
declare module "./api" {
  interface Commands {
    reports: [{}, Report[]];
    generate: [{ kind: Kind; at?: string }, Report];
  }
}
export function Reports() {
  const { t, cycle, call, refresh, format, notify, fail, home, go, selected } =
    useUI();
  const list = useData(() => call("reports", {}), [cycle]);
  const [exporting, show] = useState(false);
  const [id, select] = useState<string | undefined>(selected),
    [kind, setKind] = useState<Kind>("daily"),
    [at, setAt] = useState(""),
    [busy, wait] = useState(false);
  const r = list.data?.find((r) => r.id === id) ?? list.data?.[0];
  async function generate() {
    wait(true);
    try {
      if (at && !/(Z|[+-]\d\d:\d\d)$/.test(at)) throw { code: "invalid_time" };
      const report = await call("generate", { kind, at: at || undefined });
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
      >
        <button className="primary" disabled={busy} onClick={generate}>
          <Newspaper />
          {t("生成简报", "Generate")}
        </button>
      </Title>
      <div className="columns">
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
      </div>
      {!list.data ? (
        <Load {...list} />
      ) : !r ? (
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
          <section className="pane stack">
            <h2>{t("历史归档", "Archive")}</h2>
            {list.data.map((x) => (
              <button
                className={"list-row " + (r.id === x.id ? "active" : "")}
                key={x.id}
                onClick={() => select(x.id)}
              >
                <CalendarDays />
                <span>
                  {x.body.title}
                  <small>
                    {x.body.period.key.split("/")[1]} · v{x.revision}
                  </small>
                </span>
              </button>
            ))}
          </section>
          <article className="pane stack report">
            <div className="row between wrap">
              <h1>{r.body.title}</h1>
              <button onClick={() => show(true)}>
                <Download />
                {t("导出公开版", "Export public copy")}
              </button>
            </div>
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
            <small>
              {format(r.at)} · {r.body.period.key} · v{r.revision}
            </small>
            {r.body.sections.map((s, i) => (
              <section key={i}>
                <h3>{s.heading}</h3>
                {s.lines.map((line, i) => (
                  <p key={i}>{line}</p>
                ))}
                {s.refs.map((ref) => (
                  <small key={ref}>[{ref}]</small>
                ))}
              </section>
            ))}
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
                  {s.source} · {s.reference} · {format(s.observed_at)}
                </small>
                <small>{s.url}</small>
              </div>
            ))}
            <small className="break">SHA-256 · {r.digest}</small>
          </article>
        </div>
      )}
    </section>
  );
}
