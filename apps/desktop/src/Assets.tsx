import { useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  ChevronRight,
  History,
  Search,
  Upload,
} from "lucide-react";
import {
  Badge,
  Empty,
  errorLabel,
  labels,
  Load,
  Modal,
  platform,
  Priority,
  TaskTable,
  Title,
  useData,
  useUI,
  Version,
} from "./ui";
import type { ComponentRow, Task, Decision, Failure, Detail } from "./api";

export function Pager({
  offset,
  move,
  more,
  size = 200,
}: {
  offset: number;
  move: (n: number) => void;
  more: boolean;
  size?: number;
}) {
  const { t } = useUI();
  if (!offset && !more) return null;
  return (
    <div className="row right pager">
      <button
        disabled={!offset}
        onClick={() => move(Math.max(0, offset - size))}
      >
        <ArrowLeft />
        {t("上一页", "Previous")}
      </button>
      <span>{1 + offset / size}</span>
      <button disabled={!more} onClick={() => move(offset + size)}>
        {t("下一页", "Next")}
        <ArrowRight />
      </button>
    </div>
  );
}

export function Assets() {
  const { home, t, call, asOf, go, openImport, format, cycle, selected } =
    useUI();
  const [search, find] = useState(""),
    [offset, move] = useState(0),
    [row, select] = useState<ComponentRow>(),
    [history, toggle] = useState(false),
    [index, seek] = useState(0);
  const list = useData(
    () =>
      call("inventory", { filter: search, offset, snapshot: selected }, asOf),
    [search, selected, asOf, offset, cycle],
  );
  const snaps = useData(
    () => call("snapshots", { offset: index }, asOf),
    [asOf, index, cycle],
  );
  const coverage = useData(() => call("coverage", {}, asOf), [cycle, asOf]);
  const names = labels(t);
  const switchBatch = (id?: string) => {
    go("assets", id, asOf);
    find("");
    move(0);
    toggle(false);
  };
  const last = snaps.data?.find((s) => s.id === selected);
  return (
    <div className="scroll padded">
      <Title
        title={t("资产清单", "Inventory")}
        subtitle={
          asOf
            ? format(asOf)
            : t(
                home.components +
                  " 个组件 · " +
                  home.snapshots +
                  " 批快照 · 本机保存",
                home.components +
                  " components · " +
                  home.snapshots +
                  " snapshots · On this device",
              )
        }
      >
        <button onClick={() => toggle(true)}>
          <History />
          {t("清单批次", "Snapshots")}
        </button>
        {!asOf && (
          <button className="primary" onClick={() => openImport("device_csv")}>
            <Upload />
            {t("导入清单", "Import inventory")}
          </button>
        )}
      </Title>
      <div className="row wrap toolbar">
        <div className="searchbox">
          <Search />
          <input
            type="search"
            placeholder={t(
              "筛选设备、项目、包名、版本或依赖",
              "Filter assets, projects, packages, versions or dependencies",
            )}
            aria-label={t("筛选清单", "Filter inventory")}
            value={search}
            onChange={(e) => {
              move(0);
              find(e.target.value);
            }}
          />
        </div>
        {selected && (
          <button onClick={() => switchBatch()}>
            <ArrowLeft />
            {t("返回所有资产", "All assets")}
          </button>
        )}
      </div>
      <section className="pane">
        <div className="row between wrap">
          <h2>
            {selected
              ? t("快照明细", "Snapshot details")
              : t("每个组件的最新观测", "Latest observation per component")}
          </h2>
          {selected && (
            <small>
              {last?.format} {format(last?.observed)} · <code>{selected}</code>
            </small>
          )}
        </div>
        {list.error || !list.data ? (
          <Load {...list} />
        ) : !list.data.length ? (
          <Empty
            title={
              search
                ? t("没有符合条件的条目", "No matching records")
                : t("还没有清单记录", "No inventory yet")
            }
          >
            {t(
              "支持设备 CSV / JSON、CycloneDX、SPDX、npm、Cargo 和 uv 锁文件。缺失记录不会视为已修复。",
              "Import device CSV / JSON, CycloneDX, SPDX, npm, Cargo or uv lock files. Missing entries never prove a fix.",
            )}
          </Empty>
        ) : (
          <div className="tablewrap">
            <table className="records inventory">
              <thead>
                <tr>
                  <th>{t("组件 / 生态", "Component / Ecosystem")}</th>
                  <th>{t("资产 / 项目", "Asset / Project")}</th>
                  <th>{t("版本", "Version")}</th>
                  <th>{t("范围 / 覆盖", "Scope / Coverage")}</th>
                  <th>{t("实测时间", "Collected")}</th>
                  <th>{t("依赖", "Dependency")}</th>
                </tr>
              </thead>
              <tbody>
                {list.data.slice(0, 200).map((c, i) => (
                  <tr key={i} className="opens" onClick={() => select(c)}>
                    <td>
                      <button className="link" onClick={() => select(c)}>
                        {c.product}
                      </button>
                      <small>{c.ecosystem || names.unknown}</small>
                    </td>
                    <td>
                      {c.asset}{" "}
                      {c.critical && (
                        <span className="tag warn">
                          {t("关键资产", "Critical asset")}
                        </span>
                      )}
                      <small>{platform(c.platform)}</small>
                    </td>
                    <td>
                      <Version value={c.version} />
                    </td>
                    <td>
                      {names[c.scope] ?? c.scope}
                      <small>{names[c.coverage] ?? c.coverage}</small>
                    </td>
                    <td data-name={t("实测时间", "Collected")}>
                      <time>{format(c.collected_at)}</time>
                    </td>
                    <td data-name={t("依赖", "Dependency")}>
                      {names[c.dependency] ?? c.dependency}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            <Pager offset={offset} move={move} more={list.data.length > 200} />
          </div>
        )}
      </section>
      <p className="footnote">
        {t(
          "离线匹配仅覆盖本工作区已保存的公告。未导入或过期的生态数据会留下覆盖缺口。",
          "Offline matching covers saved advisories only. Missing or stale ecosystem data leaves coverage gaps.",
        )}
      </p>
      <section className="pane">
        <div className="row between wrap">
          <h2>{t("OSV 本地覆盖", "Local OSV coverage")}</h2>
          {!asOf && (
            <button onClick={() => openImport("osv_zip")}>
              <Upload />
              {t("导入生态数据", "Import ecosystem")}
            </button>
          )}
        </div>
        {!coverage.data || coverage.error ? (
          <Load {...coverage} />
        ) : !coverage.data.length ? (
          <p className="muted">
            {t(
              "没有离线 OSV 数据。请导入获授权的 JSON 或分生态 ZIP。",
              "No offline OSV data. Import authorized JSON or a per-ecosystem ZIP.",
            )}
          </p>
        ) : (
          <div>
            {coverage.data.map((c) => (
              <div key={c.ecosystem} className="list-row">
                <span>
                  {c.ecosystem || names.unknown} · {c.count}
                  <small>{format(c.last)}</small>
                </span>
                {!!c.stale && (
                  <span className="tag warn">{names.epss_stale_osv}</span>
                )}
              </div>
            ))}
          </div>
        )}
        <small>
          {t(
            "显示已导入修订数及最近观察时间。超过七天提示更新，记录数量无法证明生态覆盖完整。",
            "Revision counts and latest observations. Refresh after seven days. Counts cannot establish complete coverage.",
          )}
        </small>
      </section>
      {history && (
        <Modal
          title={t("清单批次", "Inventory snapshots")}
          close={() => toggle(false)}
        >
          {!snaps.data || snaps.error ? (
            <Load {...snaps} />
          ) : !snaps.data.length ? (
            <Empty title={t("还没有批次", "No snapshots")} />
          ) : (
            <div>
              {snaps.data.slice(0, 100).map((s) => (
                <button
                  key={s.id}
                  className="list-row"
                  onClick={() => switchBatch(s.id)}
                >
                  <span>
                    {s.format} · {s.count}
                    <small>
                      {t("观察于", "Observed")} {format(s.observed)} ·{" "}
                      {names[s.coverage] ?? s.coverage}
                    </small>
                    <small className="ref">{s.id}</small>
                  </span>
                  <ChevronRight />
                </button>
              ))}
            </div>
          )}
          <Pager
            size={100}
            move={seek}
            offset={index}
            more={(snaps.data?.length ?? 0) > 100}
          />
        </Modal>
      )}
      {row && (
        <Modal title={row.product} close={() => select(undefined)}>
          <dl className="facts">
            {[
              [t("资产 / 项目", "Asset / Project"), row.asset],
              [t("版本", "Version"), row.version],
              ["purl", row.purl],
              [
                t("平台 / 架构 / 发行版", "Platform / Architecture / Distro"),
                [row.platform, row.arch, row.distro]
                  .filter(Boolean)
                  .join(" · "),
              ],
              [t("维护分支", "Branch"), row.branch],
              [t("配置前提", "Configuration"), row.conditions.join(" · ")],
              [t("许可", "License"), row.license],
              [t("依赖路径", "Dependency path"), row.path.join(" → ")],
              [t("下游依赖", "Dependencies"), row.dependencies.join(" · ")],
              [t("原始引用", "Original reference"), row.original_ref],
              [t("采集时间", "Collected"), format(row.collected_at)],
              [t("获知时间", "Observed"), format(row.observed_at)],
              [t("清单快照", "Snapshot"), row.snapshot],
            ].map(([label, value]) => (
              <div key={label}>
                <dt>{label}</dt>
                <dd>{value || names.unknown}</dd>
              </div>
            ))}
          </dl>
          <div className="right">
            <button
              onClick={() => {
                switchBatch(row.snapshot);
                select(undefined);
              }}
            >
              <History />
              {t("查看原批次", "View original snapshot")}
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}

export function Tasks() {
  const { home, call, cycle, t, format, asOf, selected, go } = useUI();
  const [search, find] = useState(""),
    [offset, move] = useState(0),
    [state, filter] = useState(""),
    [task, open] = useState<Task>();
  const list = useData(
    async () =>
      selected
        ? (await call("detail", { id: selected }, asOf)).frame.tasks
        : await call("tasks", { filter: search, offset, state }, asOf),
    [selected, search, offset, state, cycle, asOf],
  );
  const names = labels(t);
  return (
    <div className="scroll padded">
      <Title
        title={t("处置任务", "Tasks")}
        subtitle={
          selected ||
          t(
            home.open + " 项未结 · " + home.review + " 项待核实",
            home.open + " outstanding · " + home.review + " need review",
          )
        }
      >
        {selected && (
          <>
            <button onClick={() => go("feed", selected, asOf)}>
              <ArrowLeft />
              {t("事件详情", "Event details")}
            </button>
            <button onClick={() => go("tasks")}>
              {t("全部当前任务", "All current tasks")}
            </button>
          </>
        )}
      </Title>
      {!selected && (
        <div className="row toolbar">
          <div className="searchbox">
            <Search />
            <input
              type="search"
              aria-label={t("筛选任务", "Filter tasks")}
              placeholder={t(
                "搜索资产、产品、负责人或编号",
                "Filter by asset, product, owner or ID",
              )}
              value={search}
              onChange={(e) => {
                find(e.target.value);
                move(0);
              }}
            />
          </div>
          <select
            className="fit"
            aria-label={t("任务状态", "Task state")}
            value={state}
            onChange={(e) => {
              filter(e.target.value);
              move(0);
            }}
          >
            <option value="">{t("全部状态", "All states")}</option>
            <option value="outstanding">
              {t("仅未结任务", "Outstanding")}
            </option>
            {[
              "open",
              "reopened",
              "needs_review",
              "in_progress",
              "pending_verification",
              "deferred",
              "unaffected",
              "verified",
            ].map((k) => (
              <option value={k} key={k}>
                {names[k]}
              </option>
            ))}
          </select>
        </div>
      )}
      <section className="pane">
        <div className="row between wrap">
          <h2>{t("按优先级排序", "Priority queue")}</h2>
          <small>
            {t(
              "同级优先考虑关键资产和等待时间。",
              "Ties ordered by criticality and waiting time.",
            )}
          </small>
        </div>
        {!list.data || list.error ? (
          <Load {...list} />
        ) : !list.data.length ? (
          <Empty title={t("没有匹配的任务", "No matching tasks")}>
            {t(
              "请核对清单和公告的覆盖范围。",
              "Check inventory and advisory coverage.",
            )}
          </Empty>
        ) : (
          <div className="tablewrap">
            <table className="records queue">
              <thead>
                <tr>
                  <th>{t("优先级", "Priority")}</th>
                  <th>{t("资产 / 平台", "Asset / Platform")}</th>
                  <th>{t("产品 / 事件", "Product / Event")}</th>
                  <th>{t("版本 → 修复", "Version → Fix")}</th>
                  <th>{t("状态", "State")}</th>
                  <th>{t("负责人 / 截止日", "Owner / Deadline")}</th>
                  <th>{t("已更新", "Updated")}</th>
                </tr>
              </thead>
              <tbody>
                {list.data
                  .slice(offsetIfSelected(), offsetIfSelected() + 200)
                  .map((r) => (
                    <tr key={r.id} className="opens" onClick={() => open(r)}>
                      <td>
                        <Priority value={r.priority} />
                      </td>
                      <td>
                        <button className="link" onClick={() => open(r)}>
                          {r.asset}
                        </button>
                        <small>
                          {platform(r.platform)} · {names[r.scope] ?? r.scope}
                        </small>
                      </td>
                      <td>
                        {r.product}
                        <small>
                          <button
                            className="link ref"
                            onClick={(e) => {
                              e.stopPropagation();
                              go("feed", r.event_id, asOf);
                            }}
                          >
                            {r.event_id}
                          </button>
                        </small>
                      </td>
                      <td>
                        <span className="upgrade">
                          <Version value={r.installed} />
                          <ArrowRight />
                          <Version value={r.fixed} />
                        </span>
                      </td>
                      <td>
                        <Badge state={r.state} />
                      </td>
                      <td className={r.owner || r.until ? undefined : "none"}>
                        {r.owner || "—"}
                        {r.until && <small>{format(r.until, true)}</small>}
                      </td>
                      <td>
                        <time>{format(r.updated_at, true)}</time>
                      </td>
                    </tr>
                  ))}
              </tbody>
            </table>
            <Pager
              offset={offset}
              more={list.data.length > 200 + offsetIfSelected()}
              move={move}
            />
          </div>
        )}
      </section>
      <div className="footnote">
        <ul className="ranks">
          <li>
            <Priority value="P0" /> {t("立即核实", "Immediate review")}
          </li>
          <li>
            <Priority value="P1" /> {t("当日安排", "Plan today")}
          </li>
          <li>
            <Priority value="P2" /> {t("纳入维护", "Maintenance")}
          </li>
        </ul>
        <p>
          {t(
            "KEV 证明有现实利用记录，无法据此判断本机已遭入侵。",
            "KEV records real-world exploitation and cannot confirm device compromise.",
          )}
        </p>
      </div>
      {task && (
        <TaskDialog task={task} close={() => open(undefined)} reload={open} />
      )}
    </div>
  );
  function offsetIfSelected() {
    return selected ? offset : 0;
  }
}

function TaskDialog({
  task,
  close,
  reload,
}: {
  task: Task;
  close: () => void;
  reload: (t: Task) => void;
}) {
  const { t, format, call, go, asOf, cycle } = useUI(),
    names = labels(t);
  const result = useData(
    () => call("detail", { id: task.event_id }, asOf),
    [task.id, asOf, cycle],
  );
  const actions: Record<string, string> = {
    claim: t("接手或分派", "Assign"),
    defer: t("暂缓", "Defer"),
    submit: t("提交验证", "Submit for verification"),
    reopen: t("重新打开", "Reopen"),
    review: t("人工复核", "Human review"),
    correct: t("追加更正", "Correct"),
  };
  const changes = result.data?.frame.history.filter((s) => s.id === task.id);
  const work = result.data?.decisions.filter((d) => d.task_id === task.id);
  return (
    <Modal wide title={task.asset + " · " + task.product} close={close}>
      <div className="row wrap">
        <Priority value={task.priority} />
        <Badge state={task.applicability} />
        <span className="ref">{task.event_id}</span>
        <small>
          {t("记录版本", "Record version")} {task.row_version}
        </small>
      </div>
      <TaskTable tasks={[task]} />
      <div className="subtle-box">
        <h3>{t("判断依据与下一步", "Reasoning and next step")}</h3>
        <p>{task.reasons.map((s) => names[s] ?? s).join(" · ")}</p>
        <p>
          {task.state === "deferred"
            ? t(
                "到期复核，风险升级时提前回到队列。",
                "Review at expiry or earlier if risk increases.",
              )
            : !task.outstanding
              ? t(
                  "保留依据，公告修订或重新部署后自动重算。",
                  "Keep this evidence. New advisories and deployments trigger reevaluation.",
                )
              : task.applicability === "affected"
                ? task.fixed
                  ? t(
                      "核对适用分支，升级后导入同范围的新清单。",
                      "Verify the branch, update and import a new inventory for the same scope.",
                    )
                  : t(
                      "尚无已证实的修复版本，请核对厂商缓解说明。",
                      "No confirmed fix. Check vendor mitigations.",
                    )
                : t(
                    "核对公告条款，补充实测版本、平台或配置证据。",
                    "Check the claims and supply observed version, platform or configuration.",
                  )}
        </p>
        <small>
          {task.rule_version} · {task.comparator} · {format(task.updated_at)}
        </small>
      </div>
      {!result.data || result.error ? (
        <Load {...result} />
      ) : (
        <>
          <div className="row wrap">
            <button onClick={() => go("feed", task.event_id, asOf)}>
              {t("核对原文", "Evidence")}
              <ArrowUpRight />
            </button>
            <button onClick={() => go("assets", task.inventory_ref, asOf)}>
              {t("清单快照", "Inventory snapshot")}
              <ArrowUpRight />
            </button>
          </div>
          <details open={task.applicability === "conflict"}>
            <summary>
              {t("证据引用", "Evidence references")} ·{" "}
              {task.evidence_refs.length}
            </summary>
            {result.data.articles
              .filter((a) => task.evidence_refs.includes(a.evidence_id))
              .map((a) => (
                <blockquote key={a.evidence_id}>
                  <div>
                    <b>{names[a.source] ?? a.source}</b>
                    <span className="ref">{a.evidence_id}</span>
                    <span>{format(a.published_at ?? a.observed_at)}</span>
                  </div>
                  <p>{a.text}</p>
                </blockquote>
              ))}
            <span className="ref">{task.inventory_ref}</span>
          </details>
          {!asOf && (
            <DecisionForm
              key={task.row_version}
              task={task}
              detail={result.data}
              actions={actions}
              reload={reload}
            />
          )}
          <section>
            <h3>{t("状态变化", "State history")}</h3>
            <div>
              {changes
                ?.slice()
                .reverse()
                .map((r) => (
                  <button
                    className="list-row past"
                    key={r.row_version}
                    onClick={() => go("feed", r.event_id, r.updated_at)}
                  >
                    <Badge state={r.state} />
                    <span>
                      {format(r.updated_at)}
                      <small className="ref">
                        {r.advisory_ref} · {r.inventory_ref} · {r.rule_version}
                      </small>
                    </span>
                    <span className="upgrade">
                      <Version value={r.installed} />
                      <ArrowRight />
                      <Version value={r.fixed} />
                    </span>
                    <ChevronRight />
                  </button>
                ))}
            </div>
          </section>
          {!!work?.length && <h3>{t("人工记录", "Human decisions")}</h3>}
          {work?.map((d) => (
            <div className="subtle-box" key={d.request_id}>
              <strong>
                {actions[d.action]} · {d.actor} → {d.owner || "—"}
              </strong>
              <p className="original">{d.reason}</p>
              <small>
                {[
                  format(d.at),
                  d.selected_ref,
                  d.until && t("跟进期限", "Deadline") + " " + format(d.until),
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </small>
              <small className="ref">{d.evidence_refs.join(" · ")}</small>
            </div>
          ))}
        </>
      )}
    </Modal>
  );
}

function DecisionForm({
  task,
  detail,
  actions,
  reload,
}: {
  task: Task;
  detail: Detail;
  actions: Record<string, string>;
  reload: (t: Task) => void;
}) {
  const { call, t, refresh, notify, home } = useUI();
  const possible = Object.keys(actions).filter(
    (a) =>
      (
        ({
          claim: [
            "open",
            "reopened",
            "in_progress",
            "deferred",
            "needs_review",
          ].includes(task.state),
          defer: task.outstanding,
          submit: task.state === "in_progress",
          reopen: [
            "unaffected",
            "verified",
            "pending_verification",
            "deferred",
          ].includes(task.state),
          review: task.applicability === "conflict" || !!task.selected_ref,
          correct: true,
        }) as Record<string, boolean>
      )[a],
  );
  const [action, choose] = useState(possible[0]),
    [reason, note] = useState(""),
    [owner, assign] = useState(task.owner),
    [until, setEnd] = useState(""),
    [reference, pick] = useState(""),
    [busy, wait] = useState(false),
    [error, fail] = useState<Failure>();
  const latest = detail.frame.tasks.find((x) => x.id === task.id);
  const newer =
    error?.details?.current ??
    (latest?.row_version !== task.row_version ? latest : undefined);
  const deadline = ["defer", "review"].includes(action);
  async function submit() {
    wait(true);
    fail(undefined);
    const decision: Decision = {
      task_id: task.id,
      action,
      owner,
      actor: "local",
      expected_version: task.row_version,
      request_id: "",
      at: home.now,
      evidence_refs: task.evidence_refs,
      reason,
      selected_ref: action === "review" ? reference : undefined,
      until: deadline || action === "claim" ? until || undefined : undefined,
    };
    try {
      const updated = await call("decide", { decision });
      reload(updated);
      refresh();
      notify(t("已保存处置依据", "Decision saved"));
    } catch (e) {
      fail(e as Failure);
    } finally {
      wait(false);
    }
  }
  return (
    <form
      className="stack decision-form"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <div className="columns">
        <label>
          {t("处置操作", "Action")}
          <select value={action} onChange={(e) => choose(e.target.value)}>
            {possible.map((x) => (
              <option key={x} value={x}>
                {actions[x]}
              </option>
            ))}
          </select>
        </label>
        <label>
          {t("负责人", "Owner")}
          <input
            value={owner}
            maxLength={128}
            required={["defer", "claim"].includes(action)}
            onChange={(e) => assign(e.target.value)}
          />
        </label>
      </div>
      {(deadline || action === "claim") && (
        <label>
          {t("跟进期限（含时区）", "Deadline with offset")}
          {!deadline && t(" · 选填", " · optional")}
          <input
            required={deadline}
            value={until}
            placeholder="2027-03-20T15:00:00+11:00"
            onChange={(e) => setEnd(e.target.value)}
          />
        </label>
      )}
      {action === "review" && (
        <label>
          {t("临时采用的证据", "Evidence to use until review")}
          <select
            required
            value={reference}
            onChange={(e) => pick(e.target.value)}
          >
            <option value="">
              {t("请核对原文后选择", "Read the originals before selecting")}
            </option>
            {detail.articles
              .filter(
                (a) =>
                  task.evidence_refs.includes(a.evidence_id) &&
                  !a.withdrawn &&
                  a.kind !== "signal",
              )
              .map((a) => (
                <option key={a.evidence_id} value={a.evidence_id}>
                  {a.source} · {a.evidence_id}
                </option>
              ))}
          </select>
        </label>
      )}
      <label>
        {t("理由与跟进计划", "Reason and plan")}
        <textarea
          rows={2}
          value={reason}
          required
          maxLength={1200}
          onChange={(e) => note(e.target.value)}
        />
      </label>
      {action === "submit" && (
        <small>
          {t(
            "提交后等待新证据验证。本次操作不会关闭任务。",
            "Submitting leaves the task open until new evidence confirms the fix.",
          )}
        </small>
      )}
      {error && (
        <p className="danger" role="alert">
          {errorLabel(t, error)}
        </p>
      )}
      {newer ? (
        <div className="row wrap">
          <span>
            {t("已有更新", "Newer version")} · {task.row_version} →{" "}
            {newer.row_version}
          </span>
          <Badge state={newer.state} />
          <button
            type="button"
            onClick={() => {
              reload(newer);
              refresh();
            }}
          >
            {t("加载最新记录", "Load latest")}
          </button>
        </div>
      ) : (
        <div className="row right">
          <button disabled={busy || !reason.trim()} className="primary">
            {t("记录处置", "Save decision")}
          </button>
        </div>
      )}
    </form>
  );
}
