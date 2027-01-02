import { useState } from "react";
import { Download, PencilLine, Plus, RefreshCw } from "lucide-react";
import { errorLabel, Group, Modal, useData } from "./ui";
import type { Source } from "./api";
import {
  Busy,
  ErrorText,
  Heading,
  Pages,
  Pill,
  roleName,
  useTeam,
  type List,
  type Rights,
} from "./teamApi";
type Member = Rights & {
  subject: string;
  active: boolean;
  actor?: string;
  changed_at?: string;
};
type Budget = { daily: number; monthly: number };
const blank: Member = {
  subject: "",
  active: true,
  admin: false,
  can_export: false,
  role: "reader",
};

export function Members() {
  const { api, t, cycle, format } = useTeam();
  const members = useData(() => api<List<Member>>("members"), [cycle]);
  const [current, select] = useState<Member>();
  return (
    <>
      <Heading title={t("成员与预算", "Members and budget")}>
        <button className="primary" onClick={() => select(blank)}>
          <Plus />
          {t("添加成员", "Add member")}
        </button>
      </Heading>
      <Group
        title={t("成员权限", "Memberships")}
        note={
          <>
            {t(
              "管理权限与业务角色分别授予。管理员须具备复核员角色才能审批。",
              "Admin and business permissions are separate. Approval requires the reviewer role.",
            )}
            <small>
              {members.data?.items.filter((m) => m.active).length ?? 0}{" "}
              {t("位活跃成员", "active")}
            </small>
          </>
        }
      >
        {!members.data || members.error ? (
          <Busy {...members} />
        ) : (
          <div>
            {members.data.items.map((m) => (
              <button
                className="list-row"
                key={m.subject}
                onClick={() => select(m)}
              >
                <span>
                  {m.subject}
                  <small>
                    {m.actor} · {format(m.changed_at)}
                  </small>
                </span>
                <span className={"team-grant" + (m.active ? "" : " muted")}>
                  {roleName(t, m)}
                  <small>
                    {m.active
                      ? m.can_export
                        ? t("可导出", "Export enabled")
                        : t("禁用导出", "No export")
                      : t("已撤权", "Revoked")}
                  </small>
                </span>
                <PencilLine />
              </button>
            ))}
          </div>
        )}
      </Group>
      <BudgetPanel />
      {current && (
        <EditMember initial={current} close={() => select(undefined)} />
      )}
    </>
  );
}
function EditMember({
  initial,
  close,
}: {
  initial: Member;
  close: () => void;
}) {
  const { api, t, notify, refresh } = useTeam();
  const [form, edit] = useState(initial),
    [busy, wait] = useState(false),
    [error, fail] = useState<unknown>(),
    [confirmed, confirm] = useState(false);
  function update(partial: Partial<Member>) {
    const next = { ...form, ...partial };
    if (next.role === "reader" && !next.admin) next.can_export = false;
    edit(next);
    confirm(false);
  }
  return (
    <Modal
      title={
        initial.subject
          ? t("修改权限", "Edit access")
          : t("添加成员", "Add member")
      }
      close={() => !busy && close()}
    >
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          if (busy || !confirmed) return;
          wait(true);
          fail(null);
          const { subject, role, active, admin, can_export } = form;
          api("member", {
            subject: subject.trim(),
            role,
            active,
            admin,
            can_export,
          })
            .then(() => {
              notify(t("成员权限已更新", "Membership saved"));
              refresh();
              close();
            })
            .catch(fail)
            .finally(() => wait(false));
        }}
      >
        <label>
          {t("OIDC 主体标识 sub", "OIDC subject (sub)")}
          <input
            required
            autoComplete="off"
            maxLength={255}
            disabled={!!initial.subject}
            value={form.subject}
            onChange={(e) => update({ subject: e.target.value })}
          />
        </label>
        <label>
          {t("业务角色", "Business role")}
          <select
            value={form.role}
            onChange={(e) => update({ role: e.target.value as Member["role"] })}
          >
            {(["reader", "analyst", "reviewer"] as const).map((role) => (
              <option key={role} value={role}>
                {roleName(t, { ...blank, role })}
              </option>
            ))}
          </select>
        </label>
        <div>
          <label className="switch">
            <input
              type="checkbox"
              checked={form.admin}
              onChange={(e) => update({ admin: e.target.checked })}
            />
            {t(
              "管理成员、预算、审计与来源",
              "Manage users, budget, audit and sources",
            )}
          </label>
          <label className="switch">
            <input
              type="checkbox"
              disabled={form.role === "reader" && !form.admin}
              checked={form.can_export}
              onChange={(e) => update({ can_export: e.target.checked })}
            />
            {t("允许导出脱敏统计", "Allow aggregate exports")}
          </label>
          {initial.subject && (
            <label className="switch">
              <input
                type="checkbox"
                checked={form.active}
                onChange={(e) => update({ active: e.target.checked })}
              />
              {t("保留成员访问权", "Active membership")}
            </label>
          )}
        </div>
        {!form.active && (
          <p className="danger">
            {t(
              "撤权将阻止后续读写，并取消该成员的待运行任务。再次加入需重新登录。",
              "Revocation blocks reads and writes and cancels this member’s queued work. Rejoining requires a new sign-in.",
            )}
          </p>
        )}
        <label className="check">
          <input
            type="checkbox"
            checked={confirmed}
            onChange={(e) => confirm(e.target.checked)}
          />
          {t("已核对身份及权限范围", "I verified the identity and permissions")}
        </label>
        <ErrorText error={error} />
        <div className="right">
          <button
            className="primary"
            disabled={!confirmed || busy || !form.subject.trim()}
          >
            {form.active
              ? t("保存授权", "Save access")
              : t("撤销访问", "Revoke access")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
function BudgetPanel() {
  const { t, api, cycle, notify, refresh } = useTeam();
  const value = useData(() => api<Budget>("budget"), [cycle]);
  const [input, edit] = useState<Budget>(),
    [error, fail] = useState<unknown>(),
    [busy, wait] = useState(false);
  const data = input ?? value.data;
  if (!data || value.error) return <Busy {...value} />;
  return (
    <Group
      title={t("团队预算", "Team budget")}
      note={t(
        "单位为百万分之一美元。当前团队服务只提供离线摘要及分析预览，保存限额不会开启付费调用。",
        "Units are millionths of a US dollar. This service offers aggregate reports and analysis previews. Saving limits leaves paid inference off.",
      )}
    >
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          if (busy) return;
          wait(true);
          fail(null);
          api("set_budget", {
            ...data,
            daily: data.daily,
            monthly: data.monthly,
            unit: undefined,
            cloud: undefined,
          })
            .then(() => {
              notify(t("已保存预算", "Budget saved"));
              edit(undefined);
              refresh();
            })
            .catch(fail)
            .finally(() => wait(false));
        }}
      >
        <div className="columns">
          {(["daily", "monthly"] as const).map((k) => (
            <label key={k}>
              {k === "daily"
                ? t("日上限", "Daily cap")
                : t("月上限", "Monthly cap")}
              <input
                type="number"
                min={0}
                max={1e12}
                required
                value={data[k]}
                onChange={(e) =>
                  edit({
                    daily: data.daily,
                    monthly: data.monthly,
                    [k]: Number(e.target.value),
                  })
                }
              />
            </label>
          ))}
        </div>
        <ErrorText error={error} />
        <div className="row">
          <button disabled={busy || data.daily > data.monthly}>
            {t("保存预算", "Save budget")}
          </button>
        </div>
      </form>
    </Group>
  );
}
type TeamSource = {
  config: Source;
  health?: {
    enabled: boolean;
    last_success?: string;
    error?: string;
    cursor?: string;
  };
};
type Job = {
  job_id: string;
  source: string;
  attempt: number;
  status: string;
  progress: number;
  error?: string;
  next_run: string;
  result?: { added: number; skipped: number };
};
export function TeamSources() {
  const { t, api, cycle, format, space, notify, refresh } = useTeam();
  const [offset, change] = useState(0),
    [busy, wait] = useState(false),
    [error, fail] = useState<unknown>();
  const list = useData(() => api<List<TeamSource>>("sources"), [cycle]);
  const jobs = useData(
    () => api<List<Job>>("jobs", { limit: 50, offset }),
    [cycle, offset],
  );
  async function send(
    action: string,
    id: string,
    fields: Record<string, unknown> = {},
  ) {
    wait(true);
    fail(null);
    try {
      const result = await api<{ status?: string }>(action, fields, id);
      refresh();
      notify(result.status ?? t("来源已更新", "Source updated"));
    } catch (e) {
      fail(e);
    } finally {
      wait(false);
    }
  }
  return (
    <>
      <Heading title={t("来源与作业", "Sources and jobs")}>
        <button onClick={refresh}>
          <RefreshCw />
          {t("刷新进度", "Refresh jobs")}
        </button>
      </Heading>
      <section className="pane">
        <h2>{t("公开来源", "Public sources")}</h2>
        <p className="muted small">
          {t(
            "启用后手动采集当前页。每页完成后保存进度，遇到限流会延后重试。",
            "Start each page manually after enabling a source. Successful pages advance the cursor. Throttled requests retry later.",
          )}
        </p>
        <ErrorText error={error} />
        {!list.data || list.error ? (
          <Busy {...list} />
        ) : (
          <div className="sources">
            {list.data.items.map(({ config: c, health: h }) => (
              <div key={c.id} className="source-row team-line">
                <div>
                  <div className="row wrap">
                    <strong>{c.name}</strong>
                    {h?.enabled && (
                      <span className="tag good">{t("启用", "Enabled")}</span>
                    )}
                  </div>
                  <small>
                    {c.license} · {c.estimate}
                  </small>
                  {h?.error && (
                    <p className="danger">
                      {errorLabel(t, { code: h.error }, true)}
                    </p>
                  )}
                </div>
                <small>
                  {t("上次成功", "Last success")} · {format(h?.last_success)}
                </small>
                {space.admin ? (
                  <div className="row wrap">
                    <button
                      className="quiet"
                      disabled={busy}
                      onClick={() =>
                        void send("configure", c.id, { enabled: !h?.enabled })
                      }
                    >
                      {h?.enabled ? t("停用", "Disable") : t("启用", "Enable")}
                    </button>
                    <button
                      disabled={busy || !h?.enabled}
                      onClick={() =>
                        void send("sync", c.id, { cursor: h?.cursor })
                      }
                    >
                      <RefreshCw />
                      {h?.cursor
                        ? t("采集下一页", "Fetch next page")
                        : t("开始同步", "Sync now")}
                    </button>
                  </div>
                ) : (
                  <div className="row">
                    {!h?.enabled && <small>{t("停用", "Disabled")}</small>}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </section>
      <section className="pane">
        <h2>{t("作业状态", "Job queue")}</h2>
        {!jobs.data || jobs.error ? (
          <Busy {...jobs} />
        ) : (
          <>
            {!jobs.data.items.length && (
              <p className="muted">{t("暂无作业。", "No jobs yet.")}</p>
            )}
            <div>
              {jobs.data.items.map((j) => (
                <div className="job team-line" key={j.job_id}>
                  <div className="break">
                    <b>
                      {j.source} · {j.progress}%
                    </b>
                    <small>
                      <span className="ref">{j.job_id}</span> · {j.attempt} / 4
                    </small>
                    {j.error && (
                      <small>{errorLabel(t, { code: j.error }, true)}</small>
                    )}
                    {j.status === "retry" && (
                      <small>{format(j.next_run)}</small>
                    )}
                    {j.result && (
                      <small>
                        {t("新增", "Added")} {j.result.added} ·{" "}
                        {t("跳过", "Skipped")} {j.result.skipped}
                      </small>
                    )}
                  </div>
                  <Pill value={j.status} />
                  {space.admin &&
                    (j.status === "failed" || j.status === "cancelled" ? (
                      <button
                        onClick={() => void send("retry_job", j.job_id)}
                        disabled={busy}
                      >
                        {t("重试", "Retry")}
                      </button>
                    ) : (
                      j.status !== "done" && (
                        <button
                          onClick={() => void send("cancel_job", j.job_id)}
                          disabled={busy}
                        >
                          {t("取消", "Cancel")}
                        </button>
                      )
                    ))}
                </div>
              ))}
            </div>
            <Pages change={change} next={!!jobs.data.more} offset={offset} />
          </>
        )}
      </section>
    </>
  );
}
type RecordRow = {
  id: string;
  actor: string;
  result: string;
  at: string;
  object: string;
  operation: string;
};
export function TeamAudit() {
  const { t, api, cycle, format, notify } = useTeam();
  const [offset, change] = useState(0),
    [error, fail] = useState<unknown>(),
    [busy, wait] = useState(false);
  const log = useData(
    () => api<List<RecordRow>>("audit", { limit: 50, offset }),
    [cycle, offset],
  );
  return (
    <>
      <Heading
        title={t("审计记录", "Audit log")}
        subtitle={t(
          "记录只追加。主体和对象使用工作区内的代号。",
          "Append-only records. Subject and object codes are scoped to this workspace.",
        )}
      >
        <button
          disabled={busy}
          onClick={() => {
            wait(true);
            fail(null);
            api<{ digest: string }>("audit_export", { limit: 50, offset })
              .then((r) =>
                notify(
                  t("已导出本页审计", "Audit page saved") +
                    " · " +
                    r.digest.slice(0, 16),
                ),
              )
              .catch(fail)
              .finally(() => wait(false));
          }}
        >
          <Download />
          {t("导出本页审计", "Export audit page")}
        </button>
      </Heading>
      <ErrorText error={error} />
      <section className="pane">
        {!log.data || log.error ? (
          <Busy {...log} />
        ) : (
          <>
            <div
              className="tablewrap"
              role="region"
              aria-label={t("审计记录", "Audit log")}
              tabIndex={0}
            >
              <table className="spread">
                <thead>
                  <tr>
                    <th>{t("操作", "Operation")}</th>
                    <th>{t("时间", "Time")}</th>
                    <th>{t("主体", "Subject")}</th>
                    <th>{t("对象", "Object")}</th>
                    <th>{t("结果", "Result")}</th>
                  </tr>
                </thead>
                <tbody>
                  {log.data.items.map((row) => (
                    <tr key={row.id}>
                      <td>{row.operation}</td>
                      <td>
                        <time>{format(row.at)}</time>
                      </td>
                      <td>
                        <span className="ref break">{row.actor}</span>
                      </td>
                      <td>
                        <span className="ref break">{row.object}</span>
                      </td>
                      <td>
                        <Pill value={row.result} />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <Pages change={change} offset={offset} next={!!log.data.more} />
          </>
        )}
      </section>
    </>
  );
}
