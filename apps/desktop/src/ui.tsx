import {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import {
  CheckCircle2,
  CircleHelp,
  AlertCircle,
  RotateCcw,
  LoaderCircle,
  Database,
  Clock3,
  X,
  RefreshCw,
  Search,
} from "lucide-react";
import type { Call, Failure, Home, Task, Rule } from "./api";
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
export function errorLabel(t: T, error: unknown) {
  const e = error as Failure;
  const labels: Record<string, string> = {
    offline: t(
      "当前为离线模式，请先在设置中允许联网。",
      "Enable networking in Settings first.",
    ),
    invalid_time: t(
      "请选择有效时点，写明时区并核对先后顺序。",
      "Choose valid, ordered timestamps including their UTC offsets.",
    ),
    invalid_pdf: t(
      "请检查 PDF 是否完整，并选择未加密的原件。",
      "Choose an intact, unencrypted PDF.",
    ),
    invalid_bibliography: t(
      "无法读取书目，请核对 BibTeX 字段与括号。",
      "Check BibTeX fields and delimiters.",
    ),
    license_required: t(
      "导入原件需保留正文的授权。",
      "Confirm local retention rights to import the original.",
    ),
    missing_title: t("请填写论文原题。", "Enter the original paper title."),
    hard_link_required: t(
      "本机工作区需要支持硬链接的文件系统才能可靠保存 PDF 原件。",
      "The workspace volume needs hard link support to store PDF originals safely.",
    ),
    broken_attachment: t(
      "原件丢失或校验失败，请从备份恢复。",
      "Original missing or damaged. Restore a backup.",
    ),
    invalid_json: t(
      "无法读取 JSON，请检查格式和必填字段。",
      "Check JSON structure and required fields.",
    ),
    invalid_stream: t(
      "请输入包含产品、公告编号和事件的 JSON 数据。",
      "Include product, advisory ID and events.",
    ),
    illegal_transition: t(
      "当前状态不允许此操作，请核对负责人与截止日。",
      "Check the current state, owner and deadline.",
    ),
    version_conflict: t(
      "已有更新，请检查最新版本后重新提交。",
      "A newer decision exists. Refresh before submitting.",
    ),
    file_changed: t(
      "文件在预览后发生变化，请重新选择。",
      "The file changed. Select it again.",
    ),
    file_exists: t(
      "该文件已存在，请另选名称。",
      "File exists. Choose a different name.",
    ),
    read_only: t(
      "回放只读，请先返回最新时点。",
      "Return to the latest view to edit.",
    ),
    access_denied: t("权限不足。", "Access denied."),
    stale_cursor: t(
      "数据已变动，请刷新列表。",
      "Data changed. Refresh this list.",
    ),
    network: t(
      "无法连接。保留上次成功的数据。",
      "Connection failed. The last good copy is retained.",
    ),
    missing_input: t(
      "请选择文件或粘贴内容。",
      "Choose a file or paste its contents.",
    ),
    invalid_preferences: t(
      "请检查时区和设置。",
      "Check your timezone and preferences.",
    ),
    future_view: t("此时点晚于工作区时钟。", "This date is in the future."),
    unsupported_format: t("暂不支持此格式。", "Unsupported format."),
    invalid_deadline: t(
      "请输入晚于当前时刻的有效日期和时区。",
      "Enter a future date with offset.",
    ),
    invalid_mapping: t(
      "请检查清单字段映射。",
      "Check inventory field mapping.",
    ),
    invalid_evidence: t(
      "请核对关联证据与处置理由。",
      "Check references and decision reason.",
    ),
    missing_project: t("需要项目代号。", "Provide a project ID."),
    invalid_name: t("请输入有效名称。", "Enter a valid name."),
    busy: t(
      "已有操作进行中，请稍后重试。",
      "Another operation is in progress. Try again shortly.",
    ),
    extension_mismatch: t(
      "请使用所选格式的扩展名。",
      "Use the selected file extension.",
    ),
    batch_size: t(
      "批次过大或为空，请分批选择。",
      "Select a smaller non-empty batch.",
    ),
    archive_restricted: t(
      "该版本受限或已撤回，无法归档。",
      "Restricted or withdrawn edition.",
    ),
    folder_required: t(
      "请先授权一个现有的归档目录。",
      "Authorize a folder first.",
    ),
    folder_changed: t(
      "目录发生变化，请重新选择。",
      "Folder identity changed. Select it again.",
    ),
    disk_full: t(
      "磁盘空间不足，请释放空间后重试。",
      "Free disk space and retry.",
    ),
    interrupted: t(
      "操作中断，请核对最新状态后重试。",
      "Interrupted. Check the last saved state and retry.",
    ),
    preview_changed: t(
      "授权或内容已变化，请重新核对预览。",
      "Content or permissions changed. Review the preview again.",
    ),
    storage: t("无法访问本地数据库。", "Unable to access local storage."),
    invalid_server: t(
      "请填写团队 HTTPS 根地址。隔离测试限本机回环地址。",
      "Enter the HTTPS server root. Local testing is limited to loopback.",
    ),
    login_required: t(
      "会话已失效，请退出后重新登录。",
      "Your session ended. Sign out and log in again.",
    ),
    login_expired: t(
      "本次登录已过期，请重新检查服务器。",
      "Sign-in expired. Check the server again.",
    ),
    callback_unavailable: t(
      "无法接收登录回调，请检查本机权限。",
      "Check permissions for the temporary local callback.",
    ),
    private_evidence: t(
      "检测到可能的凭据、个人标识或内部路径，请脱敏后重试。",
      "Remove credentials, personal identifiers or private paths and retry.",
    ),
    verification_evidence_required: t(
      "请先导入满足修复条件的新清单。",
      "Import a new inventory that meets the fix requirements first.",
    ),
    stale_snapshot: t(
      "数据已变动，请刷新并重新生成报告。",
      "Evidence changed. Refresh and generate a new report.",
    ),
    last_admin: t(
      "请至少保留一名活跃管理员。",
      "Keep at least one active administrator.",
    ),
    invalid_member: t(
      "请核对主体标识、角色和授权组合。",
      "Check subject, role and permissions.",
    ),
    nothing_allowed: t(
      "没有获准导出的内容。",
      "No content is eligible for export.",
    ),
    rate_limited: t(
      "来源限制请求频率，请按来源要求等待。",
      "Rate limited. Wait for the source's retry interval.",
    ),
    invalid_retry_after: t(
      "来源返回的等待时间无效，已暂停。",
      "Paused after an invalid retry interval.",
    ),
    invalid_cursor: t(
      "来源返回的分页位置异常，已保留上次进度。",
      "Unexpected page position. The saved position was preserved.",
    ),
    lease_expired: t(
      "本次任务已过期，请查看最新状态。",
      "This attempt expired. Check the latest job status.",
    ),
    unavailable: t(
      "来源暂时不可用，已保留最后成功的数据。",
      "Source temporarily unavailable. The last successful copy is preserved.",
    ),
    access_revoked: t(
      "使用权限已变更，本次结果已丢弃。",
      "Permissions changed. This result was discarded.",
    ),
    not_found: t(
      "找不到指定记录，请刷新列表。",
      "Record unavailable. Refresh the list.",
    ),
    source_disabled: t("来源未启用。", "This source is disabled."),
    weak_passphrase: t(
      "请输入至少 12 个字符的口令。",
      "Enter at least 12 characters.",
    ),
    backup_unlock: t(
      "无法解锁备份，请检查口令和文件。",
      "Cannot unlock this backup. Check the passphrase and the file.",
    ),
    corrupt_backup: t(
      "完整性校验失败，请选择完好的备份。",
      "Integrity check failed. Select an intact copy.",
    ),
    unexpected_schema: t(
      "备份结构不符合当前版本要求。",
      "The backup does not match a supported schema.",
    ),
    newer_schema: t(
      "数据版本较新，请使用兼容版本的 Argus。",
      "Use a compatible newer version of Argus.",
    ),
    unsafe_path: t(
      "请选择不含符号链接的安全路径。",
      "Choose a safe path without symbolic links.",
    ),
    unexpected_file: t(
      "工作区包含其他文件，已停止删除。",
      "Unrecognized files found. Deletion stopped.",
    ),
    invalid_endpoint: t(
      "请输入本机 HTTP 回环地址和 1024 以上的端口。",
      "Use an HTTP loopback address with a port of at least 1024.",
    ),
    invalid_model: t(
      "请核对模型名称、独立复核模型和预算。",
      "Check model names, the independent reviewer and budget.",
    ),
    model_unavailable: t(
      "模型暂不可用，请检查已保存的地址和服务。",
      "Model unavailable. Check the saved endpoint and service.",
    ),
    missing_model: t(
      "请先指定该模型的名称。",
      "Configure a name for this model first.",
    ),
    model_disabled: t("模型处理已关闭。", "Model analysis is disabled."),
    invalid_question: t(
      "请检查问题长度并移除个人资料。",
      "Check question length and remove personal details.",
    ),
    no_authorized_evidence: t(
      "没有获准分析的证据，请先查看来源授权。",
      "No evidence is eligible for analysis. Check source permissions.",
    ),
    unsupported_version: t(
      "引用未支持这个版本判断。",
      "The cited evidence does not support this version claim.",
    ),
    missing_fix: t(
      "缺少来源确认的修复版本。",
      "A source-confirmed fix is missing.",
    ),
    invalid_reference: t(
      "引文缺失、重复或不在授权范围内。",
      "A reference is missing, repeated or outside the allowed evidence.",
    ),
    unsupported_platform: t(
      "平台与引用不符。",
      "Platform not supported by the citation.",
    ),
    unsupported_number: t(
      "引文无法佐证这个数字。",
      "This number is not backed by a citation.",
    ),
    unsupported_claim: t(
      "证据不足，请核对原文。",
      "Insufficient evidence. Check the original.",
    ),
    invalid_structure: t(
      "模型结果格式不符合要求。",
      "Unexpected response structure.",
    ),
    unsafe_claim: t(
      "已隔离包含不安全内容的回答。",
      "Unsafe output has been quarantined.",
    ),
    change_requires_revisions: t(
      "变更记录需要新旧两版引文。",
      "Changes require both earlier and later references.",
    ),
    request_mismatch: t(
      "返回内容与当前请求不匹配。",
      "Response did not match the request.",
    ),
    price_unknown: t(
      "请核对价格、计费档和生效日期。",
      "Check pricing, tier and effective date.",
    ),
    context_limit: t(
      "材料超出当前上下文限制。",
      "Evidence exceeds the configured context window.",
    ),
    price_review: t(
      "支出超过预估，请核对实际价格。",
      "Actual cost exceeded the estimate. Review prices.",
    ),
    pending_reconciliation: t(
      "请先到设置页核对上次请求的费用。",
      "Reconcile the previous request in Settings first.",
    ),
    outcome_unknown: t(
      "结果未知，已保留费用预留。请先对账。",
      "The outcome is unknown. Reconcile the pending hold before retrying.",
    ),
    budget_exceeded: t(
      "已达到应用预算上限，未发出请求。",
      "App budget reached. No request was sent.",
    ),
    quota_exhausted: t(
      "服务额度不足。请核对账户或使用本机模型。",
      "Provider quota exhausted. Check your account or use a local model.",
    ),
    credential_missing: t(
      "未找到此工作区的项目密钥。",
      "No project key found for this workspace.",
    ),
    invalid_credential: t("密钥文件格式无效。", "Invalid credential file."),
    refused: t("模型拒绝了本次请求。", "The model declined the request."),
    truncated: t("模型未返回完整结果。", "Incomplete model response."),
    stale_preview: t(
      "预览已过期，请重新检查范围。",
      "Preview expired. Review the scope again.",
    ),
    credential_unavailable: t(
      "无法访问系统凭据库，请检查授权。",
      "Check access to the system credential store.",
    ),
    cancelled: t("已取消", "Cancelled"),
  };
  return (
    labels[e?.code] ??
    t("未完成操作，请检查输入或重试。", "Check the input and retry.") +
      " " +
      (e?.code ?? "")
  );
}
export function useData<TValue>(load: () => Promise<TValue>, deps: unknown[]) {
  const [data, set] = useState<TValue>(),
    [error, fail] = useState<unknown>(),
    [tick, retry] = useState(0),
    [loading, wait] = useState(true);
  useEffect(() => {
    let current = true;
    fail(undefined);
    wait(true);
    load()
      .then((v) => {
        if (current) set(v);
      })
      .catch((e) => {
        if (current) fail(e);
      })
      .finally(() => {
        if (current) wait(false);
      });
    return () => {
      current = false;
    };
  }, [...deps, tick]);
  return { data, error, loading, retry: () => retry((x) => x + 1) };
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
  search = false,
}: {
  title: string;
  children?: ReactNode;
  search?: boolean;
}) {
  return (
    <section className="placeholder">
      {search ? <Search /> : <Database />}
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
  useEffect(() => {
    const d = ref.current!;
    d.showModal();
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
      <div className="modal-body">
        <div className="row between">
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
        {children}
      </div>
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
export function Badge({ state }: { state: string }) {
  const { t } = useUI();
  const good = [
    "verified",
    "unaffected",
    "accepted",
    "done",
    "confirmed",
    "clear",
  ].includes(state);
  const Icon = good
    ? CheckCircle2
    : state === "reopened"
      ? RotateCcw
      : state === "needs_review"
        ? CircleHelp
        : state === "deferred"
          ? Clock3
          : AlertCircle;
  return (
    <span
      className={
        "badge " +
        (good ? "good" : ["failed", "P0"].includes(state) ? "bad" : "warn")
      }
    >
      <Icon />
      {labels(t)[state] ?? state}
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
