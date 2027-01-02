# 应用接口 7.0

个人版通过 Tauri IPC 调用本机 Rust 核心。团队服务通过 HTTPS 和 JSON 提供 /v1 接口。两种模式复用版本、证据和任务领域类型，数据库、登录和授权边界相互独立。个人模式不提供 HTTP 监听服务。

## 桌面命令

[前端入口](../apps/desktop/src/api.ts)为 connect(workspace)，返回带类型约束的异步函数。只有主窗口能调用 [request](../apps/desktop/src-tauri/src/main.rs)。调用形如 invoke("request", { input })。下面展示 input。命令枚举、只读范围及实际参数以 [ipc.rs](../crates/application/src/ipc.rs) 为准。

~~~json
{
  "workspace": "demo",
  "op": "events",
  "request_id": "example-read-1",
  "as_of": "2026-12-29T08:30:00+11:00",
  "query": { "q": "SC-042", "limit": 50 }
}
~~~

普通工作区 ID 从 list 或 create 的响应取得。写操作使用新的 request_id。重试已提交的业务操作时，沿用原请求编号与内容。个人版的时间来自宿主，演示固定使用合成资料的最终时刻。as_of 仅用于允许回放的读操作，不能借此将决策写回过去。路径由原生文件选择器取得。WebView 不接受 SQL、任意命令或传入的本地文件路径。

|场景|命令与调用顺序|主要约束|
|---|---|---|
|工作区|list、create、home、save_preferences、backup、restore、delete_workspace|新建和恢复不传已有工作区，恢复产生新的离线副本。删除要求名称完全相符。|
|查阅|event_sources、events、detail、crosscheck、compare、graph|查询返回 items、next、snapshot、coverage 和 stale。时间点按 observed_at 限制可见证据。|
|入库|import_preview、import_commit、import_status、cancel_import|预览返回 id、hash、计数、样本和问题行。提交传 preview_id 与原 hash，重新核对文件字节。取消还需匹配当前 attempt。|
|资产与处置|inventory、snapshots、tasks、decide、note、regroup、set_policy|决策校验任务 ID、expected_version、理由及证据。重算派生项不替换历史原文。|
|采集|sources、configure_source、sync、diagnostics、cancel|按来源 ID 调度。游标在数据库中维护。失败与重试关联 job_id。|
|分析|model_config、model_probe、analysis_preview、analyze、analyses、cited_excerpt、reconcile|先核对授权及输入，再提交相同参数和 preview_key。analyses 按 event_id 列出最近 100 次结果，selected 可指定更早的已通过缓存记录。|
|报告与交换|generate、report_index、report、publication、export_report、trace_preview、trace_export、archive_preview、archive|导出或归档必须绑定刚核对过的 fingerprint。在落盘前复查当前权限，禁止覆盖陌生文件。|
|诊断|diagnostic_counts、export_diagnostics、rebuild|导出汇总与详细作业诊断分开。重建不会重新下载来源。|
|团队|team|操作通过单独的 TeamClient 发送，外层不得携带个人工作区。|

events 的 q 和 topic 作为文本，source 为来源 ID，product 为产品子串，after 含起点、before 不含终点，按来源标注的发布时间筛选。as_of 是系统已知证据的截止时刻。所有时间使用明确时区的 RFC 3339。默认每页 50 条，最大 200 条。next 非空时用相同条件加 cursor 继续。切换工作区、排序、时间或资料版本后重新开始。graph 支持 event_id、focus、asset、compact、current_rules 和 cursor，单页最多 120 个节点及 240 条边。truncated 和 next 指示还有结果。

详情命令 `detail` 的 `has_analyses` 表示该公告在本次查询时点是否已有分析记录，包含失败记录。为真时按原有 `analyses` 命令读取历史。最新详情另带 `model_options`，仅含模式及本机、复核和云端模型名。设置无法解析时该项为 null，证据仍可查看。历史详情省略该项。完整预算和系统凭据状态仍通过设置页的 `models` 命令读取。分析预览、授权、缓存和预算校验保持不变。

### 最小回放实验

下面的 Linux 或 macOS 命令将三次请求送入同一个临时测试宿主。驱动会自动清理测试库，不读取真实用户目录。测试桥每行返回 Ok 或 Err 包装的 JSON，正式前端使用 Promise 的成功值或异常对象。

~~~sh
cargo run --locked -p argus-application --example ipc <<'INPUT'
{"request_id":"make-example","op":"create","name":"Demo","demo":true}
{"workspace":"demo","op":"events","as_of":"2026-12-29T08:30:00+11:00","query":{"q":"SC-042","limit":50}}
{"workspace":"demo","op":"detail","as_of":"2026-12-29T08:27:00+11:00","id":"SC-042"}
INPUT
~~~

第二次请求看到更正公告，第三次请求只能看到前一版。测试断言使用 [SC-042 回放契约](../contracts/README.md)。正式应用没有加载测试期望的入口。

## 团队 HTTP

[OpenAPI 3.1 规范](../contracts/team-v1.openapi.yaml)覆盖 31 个路径、34 个操作。接口面向原生客户端和服务端，拒绝带 Origin 请求头的调用。响应禁用缓存。POST 请求使用 application/json，不带查询串，每次提供 request_id。服务端正文上限 8 MiB，代理可以设置更小的限额。ID 作为单独路径段时使用 URL 编码。请勿在 URL、命令行参数或日志里放口令、会话、授权码和原始材料。

1. GET /v1/health 仅检查数据库和版本就绪。返回 status、schema、version。
2. 原生客户端生成一次性 PKCE verifier 和 S256 挑战，创建本机随机回环回调。POST /v1/auth/challenge 后，检查 issuer、授权地址和 state，经系统浏览器完成授权。POST /v1/auth/session 消费一次授权码。挑战三分钟有效。重试登录应新建授权流程。
3. 后续使用 Authorization 请求头，值为 Bearer、一个空格和返回的短期会话 token。GET /v1/workspaces 只列可访问的团队。POST /v1/auth/logout 终止会话。业务请求还需 X-Argus-Workspace 头，值为选中的 UUID。
4. 工作区、当前主体与 request_id 共同定位业务收据。相同请求返回原结果，改变操作、对象或正文返回冲突。服务端每次重新鉴权，已撤权的导出不能借助旧收据重取。写操作通常返回 audit_id。登录挑战、登出和预览有效期另受会话规则约束。

### 权限

|操作|所需权限|
|---|---|
|查看事件、图谱、证据、任务、来源、作业和报告|工作区有效成员|
|导入、备注、接手、暂缓、提交、重开、预览分析和创建报告|analyst 或 reviewer|
|独立核准、驳回、裁决|reviewer，且不能审批自己的提交|
|成员、来源配置与同步、取消及重试作业、预算、审计查询和审计导出|admin 标志|
|报告导出|can_export 且具备业务编辑角色或 admin|

reader 是基础只读角色。admin 和 can_export 各自授权。管理权限本身不附带分析员权限。团队中没有合格的独立复核员时，修复事项继续待验证。详细策略见[服务端授权](../apps/server/src/team.rs)与[任务状态转移](../apps/server/src/tasks.rs)。

### 一次典型操作

- POST /v1/imports/preview 的 format 为 vendor 或 device_csv 等受支持文本格式，input 为所选材料的 UTF-8 字符串。此步已经把内容送到团队服务器。预览绑定当前工作区与成员，15 分钟后失效。确认后把响应 id、hash 分别作为 preview_id、hash 传给 POST /v1/imports/commit，使用新的 request_id。团队接口不接收本机文件路径。
- GET /v1/events?query=Lumen&limit=50 查看事件。随后查询 /v1/events/{id}、/v1/events/{id}/diff、/v1/evidence/{id} 或 /v1/graph?seed=LM-017&depth=1&limit=120。历史时刻用 as_of。GET /v1/tasks/{id} 取得任务的 row_version 和清单证据。
- POST /v1/tasks/{id}/transition 使用 expected_version、action、reason、evidence_refs 和 request_id。暂缓附带 until。证据必须属于当前团队及对应事件。修复核准需要公告和实际清单。发生冲突时先读新记录，由成员重新决定。
- POST /v1/analysis 只接受 policy 为 preview 的授权元数据预览。POST /v1/reports 用 period、kind、locale、snapshot_id 创建报告。POST /v1/reports/{id}/export 校验权限后返回可保存的 Markdown 内容。个人版的模型、PDF、DOCX 与文件交换独立运行。
- POST /v1/sources/{id}/sync 触发已配置来源的一页采集。GET /v1/jobs/{id} 查看状态。管理者通过对应 /cancel 或 /retry 操作控制作业。使用新的请求编号，保持作业 ID 不变。取消后可能仍有已发出的网络请求，提交必须复核租约和原会话。

### 错误处理

失败返回 code、message_key、retryable、trace_id，必要时附允许显示的 details。遇到错误保留追踪号，不记录访问令牌和正文。

|状态或代码|客户端处理|
|---|---|
|400 或 415|修正字段、编码、内容类型或不支持的操作参数。|
|401 login_required|停止队列写入，重新登录。|
|403 access_denied|清空不可访问的界面数据，重新核对成员与功能授权。|
|404 not_found|回到当前工作区索引核对对象。|
|409 version_conflict、request_conflict、stale_cursor|刷新记录、核对原请求或重新分页，禁止覆盖较新的业务决定。|
|413 file_too_large|检查服务与代理上限，按资料边界分批预览。|
|503 busy 或 unavailable|检查服务和数据库，允许重试时沿用原业务请求 ID。|
|个人版 read_only、future_view|离开历史回放或修正时区。|
|个人版 rate_limited、额度耗尽或费用未知|遵守等待时间、核对可用额度或人工对账。未知计费不得自动重发。|

[团队契约测试](../tests/team_contract.py)提供完整请求、响应断言与拒绝示例。[规范校验器](../tests/openapi_contract.py)同时检查请求及响应形状。部署、身份提供方和备份参阅[团队手册](../deploy/README.md)。
