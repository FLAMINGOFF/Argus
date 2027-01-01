import { useState } from "react";
import {
  Split,
  GitMerge,
  BookOpenCheck,
  ChevronRight,
  RefreshCw,
  ShieldCheck,
  ArrowRight,
} from "lucide-react";
import {
  useUI,
  useData,
  Modal,
  Load,
  Badge,
  platform,
  Priority,
  ruleText,
  errorLabel,
  Group,
} from "./ui";
import type { Article, Detail, Task, EventRow, Rule } from "./api";

type Evidence = {
  id: string;
  revision: string;
  origin: string;
  locator: string;
  quote_hash: string;
  kind: string;
};
type Lineage = {
  root: string;
  source: string;
  active: boolean;
  withdrawn: boolean;
  copies: string[];
  claims: Evidence[];
  status: string;
};
type Link = {
  reference: string;
  original: string;
  target: string;
  reason: string;
  at: string;
  request: string;
};
type Policy = {
  version: string;
  at: string;
  cvss: number;
  percentile: number;
  preferred_source?: string;
};
type PolicyEdit = Omit<Policy, "version" | "at"> & { expected_version: string };
type Recalculation = {
  policy: Policy;
  previous: Policy;
  evaluated: number;
  changed: number;
  examples: { before: Task; after: Task }[];
};
type Review = {
  independent: number;
  lineages: Lineage[];
  unlinked: string[];
  disputes: {
    product: string;
    platform: string;
    scope: string;
    refs: string[];
    variants: Rule[][];
  }[];
  changes: Link[];
  candidates: EventRow[];
  policy: Policy;
};
declare module "./api" {
  interface Commands {
    crosscheck: [{ event_id: string }, Review];
    resolve_event: [{ event_id: string }, string];
    regroup: [
      {
        change: {
          reference: string;
          expected_event: string;
          target: string;
          reason: string;
        };
      },
      Link[],
    ];
    policies: [{}, Policy[]];
    set_policy: [{ edit: PolicyEdit }, Recalculation];
  }
}
export function SourceReview({
  detail,
  open,
}: {
  detail: Detail;
  open: (a: Article) => void;
}) {
  const { t, call, cycle, asOf, go, format, refresh, notify } = useUI();
  const [show, toggle] = useState(false),
    [ref, choose] = useState(""),
    [target, setTarget] = useState(""),
    [reason, explain] = useState(""),
    [error, fail] = useState<unknown>(),
    [busy, wait] = useState(false);
  const event = detail.frame.events[0];
  const result = useData(
    () =>
      show
        ? call("crosscheck", { event_id: event.id }, asOf)
        : Promise.resolve(undefined),
    [show, cycle, event.id, asOf],
  );
  const d = result.data;
  const article = (id: string) =>
    detail.articles.find((a) => a.evidence_id === id);
  const inspect = (id: string) => {
    const a = article(id);
    if (a) {
      toggle(false);
      open(a);
    }
  };
  async function regroup() {
    wait(true);
    fail(null);
    try {
      const updates = await call("regroup", {
        change: { reference: ref, expected_event: event.id, target, reason },
      });
      refresh();
      notify(
        t("已保存归并记录", "Recorded assignment") + " · " + updates.length,
      );
      toggle(false);
      go("feed", target);
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  return (
    <>
      <button onClick={() => toggle(true)}>
        <BookOpenCheck />
        {t("交叉核验", "Cross-check sources")}
      </button>
      {show && (
        <Modal
          title={t("交叉核验", "Cross-check sources")}
          wide
          close={() => toggle(false)}
        >
          {!d || result.error || result.loading ? (
            <Load {...result} />
          ) : (
            <div className="stack">
              <div className="row between wrap">
                <b>
                  {d.independent}{" "}
                  {t(
                    "组有效独立来源",
                    d.independent === 1
                      ? "active independent source"
                      : "active independent sources",
                  )}{" "}
                  · {event.reprints}{" "}
                  {t("篇转载", event.reprints === 1 ? "reprint" : "reprints")}
                </b>
                <code>{d.policy.version}</code>
              </div>
              <small>
                {t(
                  "只统计各上游文档的有效修订，同一来源仅计一组。转载和修订不会增加独立来源数。",
                  "Only current revisions count. Copies and updates do not create independent sources.",
                )}
              </small>
              {d.disputes.map((claim) => (
                <section key={claim.scope} className="subtle-box">
                  <div className="row wrap">
                    <Badge state="conflict" />
                    <b>
                      {claim.product} ·{" "}
                      {platform(claim.platform) || t("通用", "General")}
                    </b>
                  </div>
                  <div className="review-grid">
                    {claim.refs.map((v, index) => {
                      const a = article(v);
                      return (
                        a && (
                          <div key={v} className="stack">
                            <div>
                              <strong>{a.source}</strong>
                              <small>
                                {format(a.published_at)} ·{" "}
                                {String(a.meta?.author ?? "")}
                              </small>
                            </div>
                            <p className="original">{a.text || a.title}</p>
                            <ul className="rules">
                              {claim.variants[index].map((r, i) => (
                                <li key={i}>{ruleText(r, t)}</li>
                              ))}
                            </ul>
                            <button
                              className="link ref"
                              onClick={() => inspect(v)}
                            >
                              {v}
                              <ChevronRight />
                            </button>
                          </div>
                        )
                      );
                    })}
                  </div>
                  <p>
                    {t(
                      "争议字段需逐项核对。当前比较保留所有依据，来源偏好不能代替人工决定。",
                      "Review each disputed claim. A source preference does not resolve conflicting evidence.",
                    )}
                  </p>
                  {!!detail.frame.tasks.length && (
                    <button onClick={() => go("tasks", event.id, asOf)}>
                      <ShieldCheck />
                      {t("按资产复核", "Review by asset")}
                    </button>
                  )}
                </section>
              ))}
              <h3>{t("原文和转载链", "Evidence lineage")}</h3>
              {[...d.lineages].reverse().map((l) => {
                const a = article(l.root);
                return (
                  a && (
                    <section key={l.root} className="subtle-box">
                      <div className="row between wrap">
                        <button
                          className="link"
                          onClick={() => inspect(l.root)}
                        >
                          <b>{a.source}</b>
                          <span className="ref">{l.root}</span>
                          <ChevronRight />
                        </button>
                        <Badge state={l.status} />
                      </div>
                      <small>
                        {t("发布", "Published")} {format(a.published_at)} ·{" "}
                        {t("获知", "Observed")} {format(a.observed_at)}
                      </small>
                      {a.rules.map((r, i) => (
                        <p key={i}>
                          {r.package || a.product} ·{" "}
                          {[
                            platform(r.platform) || r.ecosystem,
                            r.arch,
                            r.distro,
                            r.branch,
                          ]
                            .filter(Boolean)
                            .join(" · ")}{" "}
                          →{" "}
                          <code>
                            {r.fixed || t("修复版未确认", "Unconfirmed fix")}
                          </code>
                        </p>
                      ))}
                      {!!l.copies.length && (
                        <div className="row wrap">
                          {t("引用该版", "Cited by")}
                          {l.copies.map((x) => (
                            <button
                              className="link ref"
                              key={x}
                              onClick={() => inspect(x)}
                            >
                              {x}
                            </button>
                          ))}
                        </div>
                      )}
                      <details>
                        <summary>
                          {t("定位和摘要", "Locators and digests")} ·{" "}
                          {l.claims.length}
                        </summary>
                        {l.claims.map((c) => (
                          <div key={c.id} className="claim-digest">
                            <b>{c.locator}</b>
                            <small>SHA-256 · {c.quote_hash}</small>
                            <small>
                              ID · {c.id} · {t("源头", "Origin")} {c.origin}
                            </small>
                          </div>
                        ))}
                      </details>
                    </section>
                  )
                );
              })}
              {!!d.unlinked.length && (
                <div className="notice">
                  {t("引用链未闭合", "Missing source links")} ·{" "}
                  {d.unlinked.join(" · ")}
                </div>
              )}
              {!asOf && (
                <>
                  <h3>{t("关联候选", "Possible matches")}</h3>
                  <small>
                    {t(
                      "标题或产品相同仅供人工核对。未确认前各自独立。",
                      "A matching title or product suggests a candidate only. Records remain separate until confirmed.",
                    )}
                  </small>
                  {!d.candidates.length ? (
                    <small>{t("无候选记录", "No candidates")}</small>
                  ) : (
                    d.candidates.map((c) => (
                      <div key={c.id} className="row between wrap">
                        <button
                          className="link"
                          onClick={() => go("feed", c.id)}
                        >
                          {c.id} · {c.title}
                        </button>
                        <button onClick={() => setTarget(c.id)}>
                          <GitMerge />
                          {t("设为目标", "Set destination")}
                        </button>
                      </div>
                    ))
                  )}
                  <form
                    className="stack decision-form"
                    onSubmit={(e) => {
                      e.preventDefault();
                      void regroup();
                    }}
                  >
                    <h3>{t("归并或拆分", "Merge or split")}</h3>
                    <p>
                      {t(
                        "将所选文档的全部修订和已声明转载移到目标事件。可输入新编号进行拆分。更正前的快照保留。",
                        "Move the document, its revisions and declared copies to another event. Enter a new ID to split. Historical frames are retained.",
                      )}
                    </p>
                    <div className="columns">
                      <label>
                        {t("选择文档", "Document")}
                        <select
                          required
                          value={ref}
                          onChange={(e) => choose(e.target.value)}
                        >
                          <option value="">
                            {t("选择原始资料", "Choose evidence")}
                          </option>
                          {detail.articles.map((a) => (
                            <option key={a.evidence_id} value={a.evidence_id}>
                              {a.source} · {a.evidence_id}
                            </option>
                          ))}
                        </select>
                      </label>
                      <label>
                        {t("目标事件编号", "Destination ID")}
                        <input
                          maxLength={128}
                          required
                          value={target}
                          onChange={(e) => setTarget(e.target.value)}
                        />
                      </label>
                    </div>
                    <label>
                      {t("更正依据", "Correction reason")}
                      <textarea
                        rows={2}
                        value={reason}
                        maxLength={1200}
                        required
                        onChange={(e) => explain(e.target.value)}
                      />
                    </label>
                    {error != null && (
                      <p className="danger" role="alert">
                        {errorLabel(t, error)}
                      </p>
                    )}
                    <div className="row right">
                      <button
                        className="primary"
                        disabled={
                          busy ||
                          !ref ||
                          !reason.trim() ||
                          !target.trim() ||
                          target === event.id
                        }
                      >
                        <Split />
                        {t("保存关联更正", "Save correction")}
                      </button>
                    </div>
                  </form>
                </>
              )}
              {!!d.changes.length && (
                <>
                  <h3>{t("关联历史", "Assignment history")}</h3>
                  {d.changes.map((l) => (
                    <div key={l.request + l.reference} className="subtle-box">
                      <div className="row wrap">
                        {l.original}
                        <ArrowRight />
                        {l.target}
                      </div>
                      <small>
                        {format(l.at)} · {l.reference}
                      </small>
                      <p className="original">{l.reason}</p>
                      {!asOf && l.target === event.id && (
                        <button
                          className="link"
                          onClick={() => {
                            setTarget(l.original);
                            choose(l.reference);
                            explain("");
                          }}
                        >
                          {t("准备反向更正", "Prepare reverse change")}
                        </button>
                      )}
                    </div>
                  ))}
                </>
              )}
            </div>
          )}
        </Modal>
      )}
    </>
  );
}

export function PolicySettings() {
  const { call, t, cycle } = useUI();
  const p = useData(() => call("policies", {}), [cycle]);
  return (
    <Group
      title={t("判断策略", "Assessment policy")}
      note={
        <>
          {t(
            "仅改变工作区判断。原文、历史和已有提醒不变。",
            "Affects workspace decisions only. Source records, past frames and notices are preserved.",
          )}
          {p.data && (
            <small>
              {t("当前规则", "Active rules")} · {p.data[0].version}
            </small>
          )}
        </>
      }
    >
      {!p.data || p.error ? (
        <Load {...p} />
      ) : (
        <PolicyForm initial={p.data[0]} history={p.data} />
      )}
    </Group>
  );
}
function PolicyForm({
  initial,
  history,
}: {
  initial: Policy;
  history: Policy[];
}) {
  const { call, t, format, refresh, go } = useUI();
  const [form, set] = useState(initial),
    [changes, update] = useState<Recalculation>(),
    [error, fail] = useState<unknown>(),
    [busy, wait] = useState(false);
  async function submit() {
    wait(true);
    fail(null);
    try {
      const result = await call("set_policy", {
        edit: {
          expected_version: form.version,
          cvss: form.cvss,
          percentile: form.percentile,
          preferred_source: form.preferred_source?.trim() || undefined,
        },
      });
      update(result);
      set(result.policy);
      refresh();
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <div className="columns">
        <label>
          {t("P1 的 CVSS 下限", "CVSS for P1")}
          <input
            type="number"
            min="0"
            max="10"
            step="0.1"
            required
            value={form.cvss}
            onChange={(e) => set({ ...form, cvss: Number(e.target.value) })}
          />
        </label>
        <label>
          {t("P1 的 EPSS 百分位下限（%）", "EPSS percentile for P1 (%)")}
          <input
            type="number"
            min="0"
            max="100"
            step="0.1"
            required
            value={Number((form.percentile * 100).toFixed(2))}
            onChange={(e) =>
              set({ ...form, percentile: Number(e.target.value) / 100 })
            }
          />
        </label>
      </div>
      <label>
        {t("优先显示的来源代码（可选）", "Preferred source ID (optional)")}
        <input
          value={form.preferred_source ?? ""}
          maxLength={150}
          placeholder="vendor"
          onChange={(e) => set({ ...form, preferred_source: e.target.value })}
        />
        <small>
          {t(
            "仅影响相符证据的选取顺序。遇到版本冲突仍须复核，已知利用信号始终优先。",
            "Breaks ties between compatible sources. Conflicts require review and known exploitation stays urgent.",
          )}
        </small>
      </label>
      {error != null && <p className="danger">{errorLabel(t, error)}</p>}
      <div className="row wrap">
        <button className="primary" disabled={busy}>
          <RefreshCw />
          {t("保存并重算", "Save and recalculate")}
        </button>
        <button
          type="button"
          onClick={() =>
            set({
              ...initial,
              cvss: 9,
              percentile: 0.95,
              preferred_source: undefined,
            })
          }
        >
          {t("填入默认值", "Use defaults")}
        </button>
        {initial.version !== form.version && (
          <button type="button" onClick={() => set(initial)}>
            {t("加载最新版本", "Load latest")}
          </button>
        )}
      </div>
      {changes && (
        <div className="subtle-box">
          <b>
            {changes.previous.version} → {changes.policy.version}
          </b>
          <p>
            {changes.evaluated} {t("项重算", "recalculated")} ·{" "}
            {changes.changed} {t("项发生变化", "changed")}
          </p>
          <div>
            {changes.examples.map(({ before: a, after: b }) => (
              <button
                type="button"
                key={b.id}
                className="list-row"
                onClick={() => go("tasks", b.event_id)}
              >
                <span>
                  {b.event_id} · {b.asset}
                  <small>
                    {a.advisory_ref} → {b.advisory_ref}
                  </small>
                </span>
                <Priority value={a.priority} />
                <ArrowRight />
                <Priority value={b.priority} />
              </button>
            ))}
          </div>
        </div>
      )}
      <details>
        <summary>{t("策略历史", "Policy history")}</summary>
        <div>
          {history.map((x) => (
            <button
              type="button"
              className="list-row"
              key={x.version}
              onClick={() => set({ ...x, version: initial.version })}
            >
              <span>
                {x.version} · CVSS {x.cvss} · EPSS{" "}
                {Math.round(x.percentile * 1000) / 10}% ·{" "}
                {x.preferred_source ?? "—"}
                <small>
                  {x.version === "argus-1"
                    ? t("出厂默认", "Default")
                    : format(x.at)}
                </small>
              </span>
              <small>{t("填入", "Apply values")}</small>
            </button>
          ))}
        </div>
      </details>
    </form>
  );
}
