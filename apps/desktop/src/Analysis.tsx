import { useState } from "react";
import { KeyRound, Eye, SlidersHorizontal, Network } from "lucide-react";
import { useUI, useData, Load, Modal, errorLabel, Group } from "./ui";
import type { Article, Detail, ModelOptions } from "./api";

type Price = {
  model: string;
  source: string;
  effective: string;
  tier: string;
  context_limit: number;
  input: number;
  cached_input: number;
  output: number;
};
type Config = ModelOptions & {
  provider: "ollama" | "mlx" | "omlx";
  endpoint: string;
  template: number;
  caps: { period: number; day: number; request: number };
  price?: Price;
};
type Budget = {
  day: number;
  period: number;
  pending: number;
  halted?: string;
  entries: {
    id: string;
    status: string;
    amount: number;
    settled?: number;
    at: number;
    model: string;
    usage?: { input: number; output: number; cached_input: number };
    price?: Price;
  }[];
};
type Models = { credential: boolean; config: Config; budget: Budget };
type Args = {
  event_id: string;
  slot: "local" | "review" | "cloud";
  purpose: "brief" | "translate" | "classify" | "question";
  question?: string;
};
type Plan = {
  request: {
    as_of: string;
    evidence: { evidence_id: string; title: string; text: string }[];
  };
  model: string;
  maximum: number;
  preview_key: string;
  cached: boolean;
};
export type CitedExcerpt = {
  evidence_id: string;
  locator: string;
  text: string;
};
type Analysis = {
  pairing?: string;
  purpose?: string;
  disputed: { version: string; evidence_refs: string[] }[];
  id: string;
  status: string;
  at: string;
  model: string;
  cached: boolean;
  brief?: {
    advisory_id: string;
    as_of: string;
    locale: string;
    claims: { kind: string; text: string; evidence_refs: string[] }[];
  };
};
declare module "./api" {
  interface Commands {
    models: [{}, Models];
    model_config: [{ config: Config }, Config];
    model_probe: [{}, string[]];
    credential: [{ clear: boolean }, boolean];
    analyses: [{ event_id: string; selected?: string }, Analysis[]];
    cited_excerpt: [{ run: string; reference: string }, CitedExcerpt];
    analysis_preview: [{ args: Args }, Plan];
    analyze: [{ args: Args; preview_key: string }, Analysis];
    reconcile: [{ id: string; amount: number }, { id: string; amount: number }];
  }
}
const dollars = (v: number) => "$" + (v / 1e6).toFixed(6);
const micros = (v: string) => Math.round(Number(v) * 1e6);
export function AnalysisPanel({
  id,
  detail,
  open,
}: {
  id: string;
  detail: Detail;
  open: (a: Article, passage: CitedExcerpt) => void;
}) {
  const { call, cycle, t, format, asOf, go, refresh, fail, notify } = useUI();
  const { articles, model_options: config } = detail;
  const [selected, selectRun] = useState<string>();
  const history = useData(
    () => call("analyses", { event_id: id, selected }, asOf),
    [cycle, id, asOf, selected],
    { enabled: detail.has_analyses },
  );
  const [args, set] = useState<Args>({
    event_id: id,
    slot: "local",
    purpose: "brief",
  });
  const [plan, preview] = useState<Plan>(),
    [busy, wait] = useState(false),
    [error, setError] = useState<unknown>();
  const accepted =
    history.data?.filter((v) => v.status === "accepted" && v.brief) ?? [];
  const recent = accepted.find((run) => run.id === selected) ?? accepted[0];
  const purposeLabel = (run: Analysis) => {
    switch (run.purpose) {
      case "classify":
        return t("主题分类", "Classification");
      case "translate":
        return t("翻译", "Translation");
      case "question":
        return t("本地问答", "Local question");
      default:
        return t("摘要与变更", "Summary and changes");
    }
  };
  const second =
    recent &&
    accepted.find(
      (item) =>
        !!recent.pairing &&
        item.pairing === recent.pairing &&
        item.model.toLowerCase() !== recent.model.toLowerCase() &&
        item.brief?.as_of === recent.brief?.as_of &&
        item.brief?.locale === recent.brief?.locale,
    );
  function align(a: Analysis) {
    return (a.brief?.claims ?? [])
      .map((c) =>
        JSON.stringify([
          c.kind,
          c.evidence_refs.slice().sort(),
          c.text.trim().replace(/\s+/g, " "),
        ]),
      )
      .sort();
  }
  const different =
    second && JSON.stringify(align(second)) !== JSON.stringify(align(recent));
  const unverified =
    history.data?.filter(
      (item) =>
        item.disputed.length && (!recent || item.pairing === recent.pairing),
    ) ?? [];
  async function cite(run: string, article: Article) {
    try {
      const passage = await call(
        "cited_excerpt",
        { run, reference: article.evidence_id },
        asOf,
      );
      if (
        passage.evidence_id !== article.evidence_id ||
        !article.text.startsWith(passage.text)
      )
        throw { code: "invalid_reference" };
      open(article, passage);
    } catch (err) {
      fail(err);
    }
  }
  function update(patch: Partial<Args>) {
    set({ ...args, ...patch });
    preview(undefined);
    setError(null);
  }
  async function analyze() {
    if (!plan || busy) return;
    wait(true);
    setError(null);
    try {
      const result = await call("analyze", {
        args,
        preview_key: plan.preview_key,
      });
      preview(undefined);
      refresh();
      if (result.status === "accepted") {
        selectRun(result.cached ? result.id : undefined);
        notify(
          result.cached
            ? t("已使用缓存结果", "Used cached result")
            : t("已完成证据核对", "Evidence checks passed"),
        );
      } else setError({ code: result.status });
    } catch (e) {
      preview(undefined);
      setError(e);
    } finally {
      wait(false);
    }
  }
  return (
    <section className="detail-section stack">
      <div className="row between wrap">
        <h3>{t("辅助分析", "Assisted analysis")}</h3>
        {!asOf && (
          <button className="quiet" onClick={() => go("settings")}>
            <SlidersHorizontal />
            {t("模型设置", "Models")}
          </button>
        )}
      </div>
      {!asOf && !config && (
        <small role="alert">
          {t(
            "无法读取模型设置，仍可核对本地证据。",
            "Model settings unavailable. Local evidence is still available.",
          )}
        </small>
      )}
      {history.error ? <Load {...history} /> : null}
      {!asOf &&
        (config?.mode === "off" ? (
          <small>
            {t(
              "模型未启用。版本判断来自本地规则。",
              "Models are disabled. Version checks use local rules.",
            )}
          </small>
        ) : (
          config && (
            <>
              <div className="columns">
                <label>
                  {t("模型", "Model")}
                  <select
                    value={args.slot}
                    onChange={(e) =>
                      update({
                        slot: e.target.value as Args["slot"],
                        purpose: "brief",
                        question: undefined,
                      })
                    }
                  >
                    <option value="local">
                      {t("本机", "Local")} · {config.local || "—"}
                    </option>
                    <option disabled={!config.review} value="review">
                      {t("独立复核", "Review")} · {config.review || "—"}
                    </option>
                    {config.mode === "public_cloud" && (
                      <option value="cloud">OpenAI · {config.cloud}</option>
                    )}
                  </select>
                </label>
                <label>
                  {t("操作", "Action")}
                  <select
                    value={args.purpose}
                    onChange={(e) =>
                      update({
                        purpose: e.target.value as Args["purpose"],
                        question: undefined,
                      })
                    }
                  >
                    <option value="brief">
                      {t("摘要与变更", "Summary and changes")}
                    </option>
                    <option value="classify">
                      {t("主题分类", "Classification")}
                    </option>
                    <option value="translate">
                      {t("翻译", "Translation")}
                    </option>
                    {args.slot !== "cloud" && (
                      <option value="question">
                        {t("本地问答", "Local question")}
                      </option>
                    )}
                  </select>
                </label>
              </div>
              {args.purpose === "question" && (
                <textarea
                  placeholder={t(
                    "就本事件已授权的证据提问",
                    "Ask about approved evidence for this event",
                  )}
                  value={args.question ?? ""}
                  onChange={(e) => update({ question: e.target.value })}
                />
              )}
              <button
                onClick={() => {
                  setError(null);
                  call("analysis_preview", { args })
                    .then(preview)
                    .catch(setError);
                }}
              >
                <Eye />
                {t("预览发送字段", "Preview model input")}
              </button>
            </>
          )
        ))}
      {plan && (
        <Modal
          title={t("确认分析范围", "Review analysis scope")}
          close={() => {
            if (!busy) preview(undefined);
          }}
          wide
        >
          <div className="stack">
            <span>
              {plan.model} · {format(plan.request.as_of)} ·{" "}
              {plan.cached
                ? t("已有缓存", "Cached")
                : t("最高预留", "Maximum hold") + " " + dollars(plan.maximum)}
            </span>
            <pre>{JSON.stringify(plan.request, null, 2)}</pre>
            <small>
              {plan.cached
                ? t(
                    "读取已确认的缓存，不发送请求。",
                    "Use the verified cache without sending a request.",
                  )
                : args.slot === "cloud"
                  ? t(
                      "仅发送上述资料、任务指令及输出结构。请求标准计费档，使用项目密钥，可能产生实际费用。",
                      "Only these excerpts, task instructions and schema are sent. Standard service tier requested. API charges may apply.",
                    )
                  : t(
                      "仅发送到已配置的本机服务。",
                      "Only the configured local endpoint will receive this request.",
                    )}
            </small>
            <button disabled={busy} className="primary" onClick={analyze}>
              {busy ? "…" : t("确认分析", "Confirm analysis")}
            </button>
          </div>
        </Modal>
      )}
      {error != null && (
        <small role="alert" className="danger">
          {errorLabel(t, error)}
        </small>
      )}
      {history.data?.[0] && history.data[0].status !== "accepted" && (
        <div className="notice">
          {history.data[0].status === "access_revoked"
            ? t(
                "涉及已撤权材料的结果已清除。",
                "Results that used revoked evidence were cleared.",
              )
            : recent
              ? t(
                  "本次未通过，保留已验证的结果。",
                  "Latest attempt did not pass. Prior results retained.",
                )
              : t(
                  "本次未生成可核验的结果。",
                  "No verified result was generated.",
                )}{" "}
          {errorLabel(t, { code: history.data[0].status })}
        </div>
      )}
      {!!unverified.length && (
        <details open className="notice">
          <summary>
            {t("未通过核验的版本说法", "Unverified version claims")}
          </summary>
          <p>
            {t(
              "下列值缺少支持，已隔离。请检查版本条款。",
              "These values lack support. Review the cited version rules.",
            )}
          </p>
          {unverified.map((item) => (
            <div key={item.id}>
              <small>
                {item.model} · {format(item.at)} ·{" "}
                {errorLabel(t, { code: item.status })}
              </small>
              {item.disputed.map((v, i) => (
                <div className="row wrap" key={i}>
                  <code>{v.version}</code>
                  {v.evidence_refs.map((id) => (
                    <button
                      className="link"
                      key={id}
                      onClick={() => {
                        const a = articles.find((s) => s.evidence_id === id);
                        if (a) cite(item.id, a);
                      }}
                    >
                      [{id}]
                    </button>
                  ))}
                </div>
              ))}
            </div>
          ))}
        </details>
      )}
      {recent && (
        <>
          {accepted.length > 1 && (
            <label>
              {t("查看分析版本", "View analysis version")}
              <select
                value={recent.id}
                onChange={(event) => selectRun(event.target.value)}
              >
                {accepted.map((run, i) => (
                  <option key={run.id} value={run.id}>
                    {i === 0 ? t("最新 · ", "Latest · ") : ""}
                    {purposeLabel(run)} · {run.model} · {format(run.at)} ·{" "}
                    {run.id.slice(0, 6)}
                  </option>
                ))}
              </select>
            </label>
          )}
          <small>
            {second
              ? different
                ? t(
                    "两份输出有差异，请核对引用。",
                    "Outputs differ. Check the underlying evidence.",
                  )
                : t("两份输出一致。", "Outputs match.")
              : t("仅单模型", "Single model only")}{" "}
            {t("模型无权更改处置状态。", "Models cannot change tasks.")}
          </small>
          {[recent, second]
            .filter((v) => !!v)
            .map((a) => (
              <div key={a!.id} className="analysis">
                <div className="row between wrap">
                  <strong>{a!.model}</strong>
                  <small>
                    {format(a!.at)} · {purposeLabel(a!)}
                  </small>
                </div>
                {a!.brief?.claims.map((claim, i) => (
                  <div key={i}>
                    {different &&
                      second &&
                      !(a === recent ? second : recent).brief?.claims.some(
                        (c) => JSON.stringify(c) === JSON.stringify(claim),
                      ) && (
                        <small className="difference">
                          {t("需逐条核对", "Check this difference")}
                        </small>
                      )}
                    <p>{claim.text}</p>
                    <div className="row wrap">
                      {claim.evidence_refs.map((ref) => {
                        const article = articles.find(
                          (a) => a.evidence_id === ref,
                        );
                        return (
                          <button
                            key={ref}
                            className="link"
                            disabled={!article}
                            onClick={() => article && cite(a!.id, article)}
                          >
                            [{ref}]
                          </button>
                        );
                      })}
                    </div>
                  </div>
                ))}
                {!asOf && (
                  <button
                    className="quiet"
                    onClick={() => {
                      const text = prompt(
                        t("说明分析错误", "Describe the issue"),
                      );
                      const reference = a!.brief?.claims[0].evidence_refs[0];
                      if (text && reference)
                        call("note", {
                          event_id: id,
                          reference,
                          text,
                          kind: "feedback",
                        })
                          .then(refresh)
                          .catch(fail);
                    }}
                  >
                    {t("反馈错误", "Report issue")}
                  </button>
                )}
              </div>
            ))}
        </>
      )}
    </section>
  );
}

export function ModelSettings() {
  const { call, cycle, t } = useUI();
  const request = useData(() => call("models", {}), [cycle]);
  // A refresh initially retains the last fetched value. Remount after the
  // saved configuration arrives, never in response to an unrelated audit.
  return (
    <Group
      title={t("模型与应用预算", "Models and app budget")}
      note={t(
        "清单和私人笔记不会发给模型。",
        "Inventory and private notes are never sent to a model.",
      )}
    >
      {request.data && !request.error ? (
        <ConfigForm
          key={JSON.stringify(request.data.config)}
          initial={request.data}
        />
      ) : (
        <Load {...request} />
      )}
    </Group>
  );
}
function ConfigForm({ initial }: { initial: Models }) {
  const { t, call, notify, fail, home, refresh, format } = useUI();
  const [c, set] = useState(initial.config),
    [price, edit] = useState<Price>(
      initial.config.price ?? {
        model: "",
        source: "https://developers.openai.com/api/docs/pricing",
        effective: "",
        tier: "standard",
        context_limit: 0,
        input: 0,
        cached_input: 0,
        output: 0,
      },
    );
  const [available, setAvailable] = useState<string[]>([]);
  const b = initial.budget;
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault();
        call("model_config", {
          config: {
            ...c,
            price:
              c.mode === "public_cloud"
                ? { ...price, model: c.cloud }
                : undefined,
          },
        })
          .then(() => {
            refresh();
            notify(t("已保存模型策略", "Model settings saved"));
          })
          .catch(fail);
      }}
    >
      <label>
        {t("处理策略", "Processing mode")}
        <select
          value={c.mode}
          onChange={(e) =>
            set({ ...c, mode: e.target.value as Config["mode"] })
          }
        >
          <option value="off">{t("关闭模型", "Disabled")}</option>
          <option value="local">{t("仅本机", "Local only")}</option>
          <option
            disabled={!home.preferences.online || home.demo}
            value="public_cloud"
          >
            {t(
              "允许云端处理授权的公开资料",
              "Cloud allowed for approved public evidence",
            )}
          </option>
        </select>
      </label>
      {c.mode !== "off" && (
        <>
          <div className="columns">
            <label>
              {t("本机服务", "Local provider")}
              <select
                value={c.provider}
                onChange={(e) =>
                  set({ ...c, provider: e.target.value as Config["provider"] })
                }
              >
                <option value="ollama">Ollama</option>
                <option value="mlx">MLX Server</option>
                <option value="omlx">oMLX</option>
              </select>
            </label>
            <label>
              {t("回环地址", "Loopback endpoint")}
              <input
                required
                type="url"
                value={c.endpoint}
                onChange={(e) => set({ ...c, endpoint: e.target.value })}
              />
            </label>
            <label>
              {t("本机模型", "Local model")}
              <input
                list="models"
                required={c.mode === "local"}
                value={c.local}
                onChange={(e) => set({ ...c, local: e.target.value })}
              />
            </label>
            <label>
              {t("第二模型（可选）", "Second model (optional)")}
              <input
                list="models"
                value={c.review}
                onChange={(e) => set({ ...c, review: e.target.value })}
              />
            </label>
          </div>
          <datalist id="models">
            {available.map((s) => (
              <option key={s}>{s}</option>
            ))}
          </datalist>
          <div className="row">
            <button
              type="button"
              onClick={() =>
                call("model_probe", {})
                  .then((a) => {
                    setAvailable(a);
                    notify(a.slice(0, 4).join(" · "));
                  })
                  .catch(fail)
              }
            >
              <Network />
              {t("测试已保存的本机连接", "Test saved local connection")}
            </button>
          </div>
          <label>
            {t("提示模板版本", "Template version")}
            <input
              type="number"
              min={1}
              required
              value={c.template}
              onChange={(e) => set({ ...c, template: Number(e.target.value) })}
            />
          </label>
        </>
      )}
      {c.mode === "public_cloud" && (
        <>
          <div className="notice">
            {t(
              "OpenAI Responses 只在确认后调用。以下为 Argus 支出上限，与账户实际余额无关。请先核实价格与数据保留政策。",
              "OpenAI Responses requires confirmation. Limits are local to Argus. Verify prices and data retention before use.",
            )}
          </div>
          <div className="columns">
            <label>
              {t("云端模型 ID", "Cloud model ID")}
              <input
                required
                value={c.cloud}
                onChange={(e) => set({ ...c, cloud: e.target.value })}
              />
            </label>
            <label>
              {t("上下文上限", "Context limit")}
              <input
                type="number"
                min={1}
                required
                value={price.context_limit}
                onChange={(e) =>
                  edit({ ...price, context_limit: Number(e.target.value) })
                }
              />
            </label>
            <label>
              {t("价格生效日", "Price effective date")}
              <input
                type="date"
                required
                value={price.effective}
                onChange={(e) => edit({ ...price, effective: e.target.value })}
              />
            </label>
            <label>
              {t("价格来源", "Pricing URL")}
              <input
                type="url"
                required
                value={price.source}
                onChange={(e) => edit({ ...price, source: e.target.value })}
              />
            </label>
            {(["input", "cached_input", "output"] as const).map((k, i) => (
              <label key={k}>
                {
                  [
                    t("输入", "Input"),
                    t("缓存输入", "Cached input"),
                    t("计费输出", "Output"),
                  ][i]
                }{" "}
                · USD / 1M tokens
                <input
                  type="number"
                  required
                  min={k === "cached_input" ? 0 : 0.000001}
                  step=".000001"
                  value={price[k] / 1e6}
                  onChange={(e) =>
                    edit({ ...price, [k]: micros(e.target.value) })
                  }
                />
              </label>
            ))}
            {(["period", "day", "request"] as const).map((k, i) => (
              <label key={k}>
                {
                  [
                    t("自然月上限", "Month cap"),
                    t("每日上限", "Day cap"),
                    t("单次上限", "Request cap"),
                  ][i]
                }{" "}
                · USD
                <input
                  type="number"
                  required
                  step="0.000001"
                  min={0}
                  value={c.caps[k] / 1e6}
                  onChange={(e) =>
                    set({
                      ...c,
                      caps: { ...c.caps, [k]: micros(e.target.value) },
                    })
                  }
                />
              </label>
            ))}
          </div>
        </>
      )}
      {(c.mode === "public_cloud" || initial.credential) && (
        <div className="row wrap">
          {c.mode === "public_cloud" && (
            <button
              type="button"
              onClick={() =>
                call("credential", { clear: false }).then(refresh).catch(fail)
              }
            >
              <KeyRound />
              {t(
                "从已有凭据文件导入系统凭据库",
                "Import existing key file into OS credential store",
              )}
            </button>
          )}
          {initial.credential && (
            <button
              type="button"
              onClick={() => {
                if (
                  confirm(
                    t(
                      "清除此工作区的系统凭据？",
                      "Remove the OS credential for this workspace?",
                    ),
                  )
                )
                  call("credential", { clear: true }).then(refresh).catch(fail);
              }}
            >
              {t("清除项目密钥", "Clear project key")}
            </button>
          )}
        </div>
      )}
      <dl className="figures">
        {[
          [t("本月使用（含预留）", "Month including holds"), b.period],
          [t("今日", "Today"), b.day],
          [t("待结算", "Pending"), b.pending],
        ].map(([name, amount]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{dollars(Number(amount))}</dd>
          </div>
        ))}
      </dl>
      {b.halted && (
        <p className="danger">
          {errorLabel(t, { code: b.halted })} ·{" "}
          {t(
            "云端已暂停，核实后再保存设置。",
            "Cloud paused. Verify before saving settings again.",
          )}
        </p>
      )}
      {!!b.entries.length && (
        <small>
          {t(
            "显示最近 100 项，未结项置顶。未确定费用的预留会跨期占用预算，对账后计入请求原月。",
            "Up to 100 entries, pending first. Holds carry over until reconciled. Final costs count toward the original month.",
          )}
        </small>
      )}
      {b.entries.map((e) => (
        <div className="ledger" key={e.id}>
          <details>
            <summary>
              {format(e.at)} · {e.model} ·{" "}
              {(
                {
                  reserved: t("已预留", "Reserved"),
                  settled: t("已结算", "Settled"),
                  reconcile: t("待对账", "Needs reconciliation"),
                  rejected: t("服务拒绝", "Rejected"),
                  rate_limited: t("限流", "Rate limited"),
                  not_sent: t("未发送", "Not sent"),
                  manual: t("已人工对账", "Reconciled"),
                } as Record<string, string>
              )[e.status] ?? e.status}
            </summary>
            <small>
              {t("请求号", "Request")} · {e.id}
            </small>
            <small>
              {t("最高预留", "Maximum hold")} · {dollars(e.amount)}
            </small>
            {e.usage && (
              <small>
                {t("输入", "Input")} {e.usage.input} ·{" "}
                {t("其中缓存", "Cached subset")} {e.usage.cached_input} ·{" "}
                {t("计费输出", "Billed output")} {e.usage.output}
              </small>
            )}
            {e.price && (
              <>
                <small>
                  {e.price.tier} · {e.price.effective} ·{" "}
                  {t(
                    "每百万输入、缓存、输出",
                    "Per million input, cached, output",
                  )}{" "}
                  {dollars(e.price.input)} / {dollars(e.price.cached_input)} /{" "}
                  {dollars(e.price.output)}
                </small>
                <small>{e.price.source}</small>
              </>
            )}
          </details>
          <code>{dollars(e.settled ?? e.amount)}</code>
          {e.status === "reconcile" && (
            <button
              type="button"
              onClick={() => {
                const cost = prompt(t("实际费用（USD）", "Actual cost in USD"));
                if (cost?.trim() && Number(cost) >= 0)
                  call("reconcile", { id: e.id, amount: micros(cost) })
                    .then(refresh)
                    .catch(fail);
              }}
            >
              {t("人工对账", "Reconcile")}
            </button>
          )}
        </div>
      ))}
      <div className="row">
        <button className="primary">{t("保存模型设置", "Save models")}</button>
      </div>
    </form>
  );
}
