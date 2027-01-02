# Argus 实施记录

## 当前交付

[7.0.0 交付清单](docs/DELIVERY.md) · [72 项验收](acceptance/results.csv) · [实测边界](docs/limits.md)

应用构建提交为 4c46eb1。V0 至 V7 的 72 项基准均按记录中的条件通过。较早条目保留当时的未完成状态、失败与复现过程，最新结论见文末及交付清单。

## 基线与约束

- 2027-01-01 UTC。起点为本地 work 与 origin/main，均为 6ef5a51d06ed08e4bfa38311a9e04b62e3adc8c1。完整历史只有上传交接包的一次提交，无已有应用或未提交修改。
- 已阅读 25 章、两幅图、契约与 72 个用例。原件保留。运行 python3 verify_handoff.py 通过 13 个摘要、72 个编号、2 份 Schema 和 5 个样例时点。此命令不验证产品。
- GitHub 连接与 CLI 登录均为 FLAMINGOFF，ID 117170753。公开仓库 FLAMINGOFF/Argus，main 未设保护，生效规则为空。仅有基线作者映射该账号，提交者为历史 GitHub 网页签名 web-flow，签名验证通过。贡献者全页含匿名查询返回唯一 User FLAMINGOFF。使用基线映射的实际隐私邮箱，仅设本仓库，两种 git var 均已复核。Actions 设置接口拒绝读取，运行结果另验。
- 环境为 Debian 13 x64，4 CPU 配额、16 GiB 内存。系统未预装 Rust，使用用户目录工具链。无 Apple、Windows 签名材料。未授权付费请求，默认离线，联调与样例分开记载。

## 实施日志

先执行 scripts/identity.py 检查交付身份。逐项状态见 acceptance/results.csv，章节对应 docs/requirements.md。恢复时先查 git status、基线和末尾记录，再对尚未解决项继续。

### V0

通过 python3 -m unittest discover -s tests -v 的 5 组模拟检查。python3 scripts/identity.py --remote 核实签名、登录、完整基线、分页和 Git 实际身份，见 docs/evidence/baseline.txt。构建工作流只读，先保留至产品就绪时一同验证。V0-08、09 最后重验。下一步为 V1 纯规则、SQLite、来源和界面。

### V1

- Rust 1.94.0、Tauri 2.13.1、React、TypeScript 和 SQLite 工作区已打通。原生命令与测试共用 Desktop::execute。桌面不开放服务端口。演示工作区从 examples/offline.json 独立导入，默认回放到首个重开时点。可创建隔离工作区、导入、查找、回放和查看来源。
- cargo test -p argus-domain 通过 5 项，包括 5040 种排列与重复输入。M1 曾丢失公告修复版本，已修复。cargo test -p argus-application 通过 9 项，含来源重试、预览摘要、跨库隔离、事务强制退出、恢复和历史只读。脚本用进程退出模拟中止，未模拟硬件断电。
- npm run build 与 npm run test:e2e（apps/desktop）通过。Playwright 驱动生产前端及 Rust 测试进程，检测到 0 个非预期请求。窄屏裁切已修复并加边界断言。Linux Tauri 编译、Windows GNU 目标 cargo check 通过，尚非安装测试。
- 真实来源响应通过 curl（CISA 镜像）、gh api（GitHub 公告）获取并交给 check_feed，记录在 docs/evidence/feed-online.jsonl。仅证明来源读取及解析入库，未验证桌面网络链路。下一步为 V2 模型与日历。

### V2

- 接入本机模型与 Responses 适配器。策略默认关闭，前端只显示凭据状态。版本化分析、字段预览和任务隔离见 models.rs、budget.rs、Analysis.tsx。未调用付费模型，实际凭据存储仅在原生平台提供。
- cargo test -p argus-application --lib --test models --test calendar 通过。检查包括回环 HTTP 替身、假引用、拒答、超时对账、余额竞争、时区、补发、旧版引用。cargo clippy --workspace --all-targets --locked -- -D warnings 和扩展浏览器回归通过，已从旧日报打开首版证据并查看去除清单和笔记的模型请求。
- Tauri 自动生成的目标平台 Schema 移出版本控制，保留原始验收 Schema。接下来为 V3 导入适配、匹配、处置及其界面。

### V3

- 导入设备 CSV / JSON、CycloneDX 1.5 和 1.6、SPDX 2.3、npm v2 和 v3、Cargo 与 uv 锁文件，支持字段映射、预览、批次、路径及独立错误行下载。对来源不明确的依赖类型保留未知。OSV 支持单项、列表与分生态 ZIP，限制文件与解压总量，只在本地匹配。
- 资产、任务页面显示适用范围、判断、优先级、原文、版本变化、分派、暂缓、提交验证、纠正与人工复核。时点视图只读，过期信号和临时判断会重算。
- cargo test -p argus-application --test inventory 通过 7 项，另运行 cargo clippy --workspace --all-targets --locked -- -D warnings 通过。npm run test:e2e 使用独立虚构 Linux 案例，接手、提交、导入新实测版本后验证通过，历史无法提交。覆盖 V3-01 至 09。下一步为 V4 关系、回放差异及索引重建。

### V4

- 在 SQLite 第 3 版加入可重建关系索引。事件、资料、标识、组件、版本、资产、修复、任务、研究与简报关系带类型约束、有效时间、观察时间和原始引用。历史从已知输入重放。可按项目切换、查看表格和证据、用现行策略试算、比较两帧并另存简报附录。仅证据发生更新的任务另列。
- cargo test -p argus-application --test graph 通过 6 项，覆盖 V4-01 至 09 的四个检查点、08:27、撤回、夏令时回拨、共享组件、历史引用、容量和重建。真实删除临时测试库的派生记录后查询及历史一致，提醒未增加。
- 在 apps/desktop 运行 ARGUS_RECORD=1 npm run test:e2e，185 条虚构消息触发截断。验证 119 个相邻节点加中心、续查、回上一页、精简、切表格与引用。录屏 artifacts/ui/graph-budget.mp4 已经 ffprobe 校验（H.264，1440×920，7 秒）。本机 Linux Chromium 测试，不代替跨平台原生安装。下一步为 V5 冲突核验和策略重算。

### V5

- 独立源、转载、明确引用、不同版本、争议区间与人工复核已接入。合并与拆分追加时间化关联，后续修订跟随同一文档的更正。原件未更动。阈值与来源偏好有独立策略版本，在受影响的事件内重新推导。恢复默认配置会产生新版本。
- 两个模型只用相同任务、时点、语言、模板、政策与引用的输入进行对齐。拒绝的版本只保留窄格式数字与有效引用供核对，不能覆盖已通过结果。策略及授权变化重新校验缓存。没有调用收费服务。
- cargo test -p argus-application --locked 通过 38 项，包括 review 4 项和 models 7 项。另复跑 feeds，成功同步后再次返回 503，保留上一次成功时间及引用且未判为撤回。cargo clippy --workspace --all-targets --locked -- -D warnings 通过。桌面端到端测试用两份虚构 Linux 材料核对 1.3.0 与 1.4.0，经过冲突审阅、人工选取范围、重算与还原。下一步为 V6 论文、导出、归档与交换。

### V6 · 本地研究库

- V6-03 至 05 已接入导入预览、原件校验、独立 PDF 解析进程、版本卡、片段定位、收藏、私人笔记、候选与周报。文章摘录只提取可定位的标题段落，无 OCR 或稳定阅读顺序时显示限制。相似题名不自动合并。SQLite 第 5 版重建标识映射。测试夹具 examples/two-column.pdf 由 scripts/make_paper.py 生成。
- cargo test -p argus-application --test research -- --nocapture 通过 3 项，核对了 8 处引文和 3 个未知字段。工作区测试与 Clippy 全过。npm run build 和 npm run test:e2e 通过，验证四次引文跳转、收藏、私人笔记以及 390 像素布局。下一步为 V6 简报交换与恢复。

### V6 · 简报与恢复

- V6-06、07、09 已实现。发布预览使用不可变简报和实时来源授权两次核对。本地记录每次导出状态与摘要。新文件同目录暂存并校验，重名时不覆盖，支持新请求重试。SQLite 第 6 版支持单份证据撤权及交换账本。
- 工作区 cargo test --workspace --locked 通过 49 项，含中途写入 2 KiB 后磁盘不足或中断的模拟、写入截断、预览后撤回、中文与空格路径以及重复请求。Clippy、桌面构建与端到端检查通过。离线演示外的本地工作区完成三次导出与一次同名拒绝。
- cargo run -p argus-application --example documents -- artifacts/docs2 生成同一虚构月报。scripts/check_documents.py 用 PyMuPDF、python-docx、markdown-it-py 和 LibreOffice 渲染文件逐项复验 60 段、9 条链接、全部 6 个版面，未发现截断或隐私标记。源字体由 scripts/build_font.py 从指定校验值构建，保留 SIL OFL 许可。下一步为 TraceGraph 与 Aether 文件交接。

### V6 · 文件交接

- 完成 V6-01、02、08。交接页逐项预览，导出采用白名单、明确授权、再次核对与独立清单。目录授权仅存于当前桌面进程。51 项工作区测试及 Clippy 通过，另在端到端测试中验收筛选、点击导入、归档、重复去重及撤权后的拒绝。
- 使用脚本独立验证 STIX 2.1，另只读加载 TraceGraph 7.0.0 原始模块 operations.parse，2 项导入、0 项失败、4 项预先排除，另通过其实际命令行转换。Aether 的目录契约与 PDF 独立读取通过，原生软件未实测。依据和复现步骤见 docs/decisions/006-exchange.md。下一步为 V7 个人加密恢复与独立团队服务。

### V7 · 本机维护与升级

- 工作区设置支持明细计数、本机脱敏诊断、age 加密备份以及按工作区名二次确认清理。启动页可将已校验的备份恢复至新目录，默认断网并关闭模型。数据库明文依赖本机账户与磁盘保护，系统凭据不写入备份。
- V7-08 在临时目录执行 cargo test --locked -p argus-application --test recovery -- --nocapture，3 项通过。5 版库副本升级至 6，故障回退再升级，修订、任务、快照、笔记、索引、边与决定的数量保持 5/2/1/1/5/34/2。未来版本拒绝写入。错误口令、损坏密文、陌生文件、清理凭据失败均安全停止。浏览器端到端经实际 Rust IPC 验证备份、恢复论文和笔记、删除恢复副本，外部网络调用 0 次。下一步为团队服务。

### V7 · PostgreSQL 服务

- 真实 HTTP 服务已通过 tests/team_contract.py 的 V7-01 至 05 服务端场景。临时 OIDC 签发方及 6 个合成成员关系，两个同名工作区，跨域搜索、详情、图谱和导出均受限。两次同时提交为 1 成功、1 版本冲突。重新授权后旧会话仍被拒绝。恢复新库与原库逐表摘要一致，已验证恢复后的查询与权限。前提与限制见 docs/decisions/007-team.md。
- PostgreSQL 17.12，cargo build --locked -p argus-server，python3 tests/team_contract.py。录入 15 条修订、12 个组件、6 个任务与 159 条脱敏审计。未使用外部组织身份服务。Clippy 与 54 项工作区测试通过。下一步为桌面团队界面、部署容器与版本化接口。

### V7 · 桌面团队工作区

- 连接页启用系统浏览器 PKCE 登录，界面核对服务和授权地址，不接收令牌。绑定端口只用于用户主动发起的团队登录。本机预览和团队预览分两步，提交内容绑定原件摘要。已接入搜索、差异、图谱、标注、任务、成员、来源、审计和报告。过期报告在服务端拒绝导出，界面已修正刷新时短暂显示可导出按钮的问题。
- V7-01 至 04 的界面证据由 python3 tests/team_desktop.py --ui 生成于 artifacts/ui/team-*.png。通过复核员独立审批、管理员撤权、只读者权限及 390 像素布局，另跑原个人模式测试，全程 WebView 无外部请求。测试宿主模拟系统浏览器跳转，真实回环回调、会话交换、Rust IPC、HTTP 和 PostgreSQL。未使用真实企业账号。下一步为容器、OpenAPI 和性能验收。

### V7 · 部署和接口

- 部署入口、独立 PostgreSQL 与 Caddy 代理见 deploy/README.md。Docker Engine 29.9.2 和 Compose v2.40.3 实测 API 非 root、迁移成功、应用角色非超级用户、HTTP 与校验证书的 HTTPS 健康响应、匿名拒绝。测试中发现并修复代理路径优先级、官方 Caddy 文件能力与内部桥接问题。新建第二套隔离容器，由 deploy/database.py --via-compose 流式备份恢复，逐表摘要相同。已停止测试项目，未删除数据卷。记录在 docs/evidence/deployment.txt。
- 采用 OpenAPI 3.1.0，文件 contracts/team-v1.openapi.yaml 经 openapi-spec-validator 0.8.5 校验。python3 tests/team_contract.py 使用 34 个操作的实测请求与响应验证 Schema，补充成功的成员列表查询后全部通过。脱敏记录见 docs/evidence/team-contracts.txt。未连接生产身份系统。下一步为第 21 章的大规模测量、异常回归和安装包核验。

### 第 21 章 · 长任务与测量工具

- 导入确认使用后台线程。在写入、重算过程中无需等待 SQLite 写锁就能查看进度和按尝试号取消。提交阶段拒绝迟到的取消。发生取消时整批回滚，重试仍校验文件。cargo test --locked -p argus-application --test import_job -- --nocapture 实测重算 1/800 时取消，原图未改变且清单和提醒均未新增，再次确认只写入一次。浏览器与并发 IPC 已完成 1 万条 CSV 的中途取消。单一 PDF 原件保存不提供中途取消。
- 发布模式 benchmark 在真实导入、投影和索引路径建立合成库。种子 764203，10 万修订、2 万组件、2 万事件、3 千任务、30 万关系。容量断言全部通过，界面预跑核对 120 节点、240 条边及表格行数。下一步由 scripts/performance.py 记录全量分布。

### 首轮测量与原生启动核验

- d4100f2 的首次受控 Linux 发布构建测量 380 个样本。4 核配额、16 GiB、Chromium 和 Rust IPC。冷启动、检索、详情、图谱、整批导入含重算的 P95 分别为 906.553、216.532、105.363、317.286、5954.817 毫秒。原始数据暂存 artifacts/performance-1，交付前对候选版复测。
- scripts/verify_package.py 可检查安装包。Windows 预构建经 7-Zip 提取、PE 和逐字节比对通过，未签名，尚未 Windows 安装。Linux 使用 scripts/container_check.py 在只读、无网络、非 root 的 Debian 容器运行真实 Tauri 发布程序。修正不可执行的临时目录后，中文空格路径首次启动与重开各 9 步均通过，独立校验 SQLite 及 PDF。此项只验证 Linux。macOS、Windows 的原生试装与构建放入只读工作流单独运行。

### 日历与归档回归

- V2-08、V6-05 和 V6-06 的补发路径上一版对 32 天以上的离线期会漏发，复现为预期补发 32，实际 0。已改为逐日历时刻推进，按类型、语言和时区保存进度，与生成的简报同事务提交。跨月草稿和定稿分别保留，连续 122 天覆盖夏令时、手动生成、回拨、重启和分页期间的补录。
- cargo test --locked -p argus-application --test calendar -- --nocapture 四项通过。档案与附录选择器使用 25 项的游标页，直达链接只读指定报告。npm run build 和 npm run test:e2e 已通过。界面生成 28 份日报、来回翻页、重开最早报告并比对原摘要，见 artifacts/ui/archive-page.png。下一步为首页统计和提醒记录。

### 统计和提醒

- 按第 03、11、12 章新增首页处置统计和收件箱。查询在同一读事务中核对每次判断的证据、清单和分母。结案时长按每次重新开启至首次验证计算。重复提醒独立比较任务、渠道、优先级和引用集合。收件箱绑定原事件，已读独立存储，历史模式只读。首页不再需要读取全部提醒。
- cargo test --locked -p argus-application --test calendar --test overview --test recovery -- --nocapture 共 10 项通过。注入 1 次重复和 1 条断链被发现，SC-042 6 次判断均可追溯、验证修复用时 22200 秒。221 条同时提醒跨页和重启验证。SQLite 5 → 7 升级、恢复与加密备份通过。
- npm run build 后运行 npm run test:e2e，核对空分母、7 天时间窗、390 像素布局、未读计数与历史详情。测试宿主使用 2027-01-01 起的单调模拟时间，生产时钟由原生系统提供。见 artifacts/ui/outcomes.png、outcomes-compact.png、inbox.png。下一步补齐 PDF 崩溃恢复。

### 受控原件与故障恢复

- 第 09、19、21 章，V1-09、V6-03。冲突回执的失败测试复现了旧路径残留。原件改在 SQLite 写锁和回执检查后校验，用同卷硬链接原子发布，恢复时校验真实文件和引用。取舍及回退见 docs/decisions/008-attachments.md。
- cargo test --locked -p argus-application --lib 8 项通过，子进程在附件写入时退出，恢复后回收未提交的原件，同一次请求重试保存一份。另测已提交的原件、被更换的相同内容文件、无关文件及符号链接，均保留。research、recovery 和 exchange 集成测试 8 项与工作区 Clippy 通过。下一步核查来源及队列异常。

### 直接连接与公开响应

- 每个自动适配器提供固定地址、显式开启、无本地持久化的 check_online。实际命令与输出见 docs/source-checks.md。当前网络策略受限，9 项应用内直连都未取得响应，统一保留重试。经环境出口，真实 KEV、GHSA 与公开 Atom 分别入库 1883、100、10 条。其他 6 个域名未放行，单独记录受阻。无付费调用，无正文入库至 Git。下一步增加并发与撤销回归。

### 采集作业隔离和取消

- V1-07、V1-09、V5-07 与第 20、21 章。复现了过期的失败覆盖后续成功、撤权中断错报为失败、相同请求号冲突后仍下载和长 Retry-After 被缩短四个问题。SQLite 第 8 版区分租约持有实例及尝试号，退出时只释放本实例作业。各工作区独立处理，订阅最多四路并发，前台按变更刷新。
- cargo fmt --all -- --check、cargo clippy --workspace --all-targets --locked -- -D warnings、cargo test --workspace --locked 共 70 项通过。npm run build 与 npm run test:sources 使用模拟下载验证离线、取消、入库、限流和保留旧副本，见 artifacts/ui/source-jobs.png。全界面测试与 Rust 编译同时进行时 PDF 子进程曾报 io，串行 npm run test:e2e 通过，下一步隔离重现。

### 并行构建中的解析进程

- V6-03 的 Linux 回归测试 tests/pdf_worker.py 在独立目录替换运行中程序的目录项，原路径必现 errors.io。Linux 改为通过 /proc/self/exe 执行正在运行的镜像，其他平台继续使用本机可执行文件。重新构建 ipc 后模拟替换通过，两页双栏提示可见，完整浏览器回归通过且额外网络请求为零。下一步复查多分支版本与许可归档。

### 修复条款和生态比较

- V3-03、V3-05 与第 10 章。回归测试在旧版确认 GHSA 等号扩大范围、OSV 多分支显示第一个修复版本、Debian 回补未识别。现已统一处理，详见 docs/decisions/002-versions.md。原始证据、比较与团队查看显示适用范围。
- cargo test --locked -p argus-domain 及 argus-application 的 feeds、inventory、graph、review 共 33 项通过，Clippy 与 npm run build 通过。个人 npm run test:e2e 和团队 python3 tests/team_desktop.py --ui 通过。下一步核对模型引用定位和故障反馈。

### 分析、复核和预算

- V2-01 至 07、09，V5-04 至 06。模型设置保存后显示旧数据和第二模型重试回到主模型均已复现并修正。引文按钮按运行记录定位原始片段，保留当前选择且切换历史帧时不显示旧帧。受控 HTTP 测试覆盖 Ollama、MLX Server 和 oMLX 的请求结构、回环连接和引用核验。
- 修复本机响应中断错误进入对账、授权撤销再恢复时回写旧回答、跨月未结预留不再显示。保留账本，撤权后删除引用该版本的分析结果。按月预算 20 美元测试 300 次模拟用量，前 227 项累计 19.976 美元，之后全部阻断。说明见 docs/decisions/003-models.md。
- cargo test --locked -p argus-application --lib --test models --test publication --test feeds 通过 32 项。Clippy、npm run build、npm run test:models 与 npm run test:e2e 通过。模型 HTTP 仅是测试替身，未发生费用。见 artifacts/ui/model-citation.png、model-review.png、model-disputed.png。下一步整理再分发许可、安装包和文档。

### 第三方依赖与打包

- 第 06、22、24 章。scripts/licenses.py 读取锁文件和原始声明，覆盖 637 个 Rust 包、138 个 npm 包，合并后 368 份声明文本。缺少随包许可文件的组件另存上游定版来源，见 THIRD_PARTY.md。未替仓库设定新许可。
- python3 scripts/licenses.py --check 重新生成并逐字核对通过。已按安装的 CLI Schema 校验 tauri.conf.json，桌面与服务容器包含依赖清单、许可、字体声明和说明。scripts/verify_package.py 增加安装包内四个文件的摘要检查。下一步复测容量并构建目标。

### 候选构建验证

- 第 21 章两轮各 380 个样本均通过。详见 docs/performance.md 与 docs/evidence/performance。数字适用于 Linux 受控环境。V7-06、07 原生试装另计。
- 在 b68ada9 以 Tauri 2 和锁定工具链构建。Windows x64 NSIS 未签名，解包检查、二进制比对和许可摘要通过。Linux 原生 WebKit 在断网、只读容器实跑两次，首启和重启均完成九步，SQLite 8、记录数与 PDF 摘要通过。详见 docs/evidence/native-*.json。
- V7-05 镜像曾继承目录过严的文件权限。改为显式设置只读许可与可遍历目录，使用 UID 10001 在只读、无网络容器逐一比对四份声明的 SHA-256 通过。构建时允许临时挂载 Cargo 信任链，见 deploy/README.md。下一步用同一 Dockerfile 复跑部署验收。

### 团队容器复测与身份门禁

- 1c04325 使用仓库 Dockerfile、可选 BuildKit 证书包和锁定依赖重建。服务部署后，迁移退出 0、API 与数据库健康，HTTP、带证书校验的 HTTPS 和未登录 401 符合预期，服务用户能够读取声明。归档镜像及摘要见 docs/evidence/container.txt。已停止隔离栈，保留测试数据卷。
- V0-01 至 07。新增远端映射模拟、提交 ID 和邮箱复查、缓存滞后有限重试。发现额外身份直接停止，保留本地交付。python3 -m unittest discover -s tests -v 共 11 项通过。python3 scripts/identity.py --remote 再查 GitHub 仍为原始基线和单一贡献者。远端终验独立进行。下一步检查入门样例和来源过滤。

### 手工导入和在线来源

- V1-05 至 09、V3-03 至 08、V4-02、V5-07。新增 examples/quickstart 的虚构公告与两份 Linux 清单。真实文件走导入预览、摘要、事务及重启。界面首次执行没能选中带发布方的来源，现按观察时点列出真实来源。另查同标题同编号两家厂商、保存组合筛选、返回列表及键盘操作。
- 回归测试复现手工文件错误清除了在线限流。现只允许持有有效作业租约的同步更新健康状态，配置调整保留限流，历史页不读取未来健康状态。三页受控 EPSS 测试中途强制退出，恢复到游标 10、随后 20、最后完成，30 个事件和来源修订全量一致。
- cargo clippy --locked --workspace --all-targets -- -D warnings、cargo test --locked -p argus-application --lib --test feeds --test storage --test quickstart --test graph 共 35 项，npm run build、npm run test:quickstart 和 npm run test:sources 通过。下一步重建候选包、整理手册与终验矩阵。

### 界面与清除边界回归

- V1-01、V3-04 至 05。复现启动页选择英语后演示仍显示中文、同平台多设备时结论未提示还有未知版本。修复演示语言和设备定位，补充主线中英文与同平台场景。npm run build、test:languages、test:quickstart、test:e2e 通过。
- V7-08 及第 22 章。向测试目录放入陌生摘要文件，复现清除时接受与内部文件同名的数据。当前迁移在事务内登记已生成快照，清除核对原件和升级备份的归属、大小和摘要。复测了陌生文件、同工作区独立副本、篡改快照、等长替换 PDF、凭据清除失败和正常清除。cargo test --locked -p argus-application --test recovery --lib 18 项、全工作区 clippy 通过。
- e5c98a5 复查容器部署和许可通过。下一步从本次代码提交重建可用平台和容器，整理文档及最终回归。

### 模型版本选择与交接回放

- V2-01 至 05、09。复现分类缓存命中后仍显示另一问答的问题。按任务绑定独立指令、预算预览与缓存键，限制提问为本机问答，允许在同事件的有效结果中选择历史。新增与撤回证据授权、观察时点、旧版引用及多操作切换的回归测试。模型使用受控回环 HTTP 服务，未连接外部推理。16 项应用单元、9 项模型集成测试、全工作区 clippy 及 test:models 通过。
- 369be8d 第三轮全部性能门槛通过。该版完整回归包括 82 项 Rust 测试、11 项 Python 单元、六组桌面测试、PostgreSQL 和 34 项 API 操作、报告与交接。tests/replay_contract.py 通过真实 IPC 重放 C1 至 C4、M1，复查 4.8.3 未修复分支及独立 Linux 边界。下一步锁定本次代码提交重建、重跑全部测试，按逐项证据交付。

### 交付候选 91a5ad2

- V1 至 V6、V7-01 至 05、08。2027-01-01 08:58 至 09:01 UTC 执行 docs/testing.md 全量回归。84 项 Rust 测试、11 项 Python 单元、6 组桌面测试、独立回放、PDF 子进程、真实服务 34 项 API 操作及 PostgreSQL 恢复通过。产物与观察值见 docs/evidence/regression.txt。检查期无已跟踪输入变化。
- 交叉构建 Windows x64 GNU NSIS 并解包校验，未签名。Debian 原生 Tauri WebView 断网两次启动和持久化自检通过。团队镜像使用只读容器和测试证书复核，归档解压后核对 81 个条目及启用 TLS 的配置。第四轮性能 380 项计时通过五个门槛。来源复测直连 0/9，出口 3/9，详见 docs/source-checks.md。无付费调用。
- 新增手册、部署与验收工具、实际截图和运行记录。V0-08、09 和 V7-09 留待远端交付及归档后据实更新。V7-06、07 原生试装单独验证。下一步按 AGENTS.md 再核实 origin、权限、姓名映射和贡献者，将受独立权限约束的只读 CI 与源码交付分开核验。

### 默认分支首次收件

- V0-08 通过。2027-01-01 09:02 UTC 首次 main 快进至 ee66bfe。跟踪分支、GitHub 分支与 ls-remote 一致。30 条新增记录的双重登录名、ID 与邮箱已逐条核对。V0-09 暂为 BLOCKED。含匿名项仅返回一名 FLAMINGOFF，贡献数仅 1，低于已实收的 31 条。原始核验输出见 docs/evidence/github.txt。
- V7-09 的清单与归档核对通过。305 项源码对照 ZIP，二进制补丁重新应用到交接基线后文件树相同。完整 Git 包离线克隆及 fsck 通过。证据见 docs/evidence/archive.txt。Windows/macOS 原生结果和统计缓存仍单列。下一步独立交付只读 CI 配置，并按主机实际运行情况更新终验。

### 附加测试程序说明

- 4e8efff 已在 main 收件，提交双身份核对通过。09:05 UTC 贡献计数仍为 1。核对发现 Linux 测试包内的使用说明未写清云端凭据后端的平台范围。更正说明和摘要，重复解压及 sha256sum 验证。两次归档仅 README.txt 与 SHA256SUMS 不同，程序摘要不变。Windows 与团队归档不变。

### 服务计费档与缓存预览

- V2-04、06、07、09。核对 OpenAI 官方 SDK 指定版本，发现默认的 auto 可能采用项目附加计费档。用测试先复现三个失败，包括更新单价后旧预览仍能发送。现明确选择标准档，回执不明确或不匹配时保留预留。分开绑定缓存与发送确认，原本免费读取的预览不能转为新付费请求。未访问任何付费账户。
- cargo test --locked -p argus-application --lib --test models 的 17 项单元、10 项集成测试、全工作区 clippy、npm run build 和 test:models 通过。已核对撤权再授权、重复点击以及缓存提示语。36a3162 的 GitHub Actions 已启动三个作业。后续以本次修复代码重复构建、完整回归和原生检查。

### Apple Silicon 应用签名

- 在 36a3162 的首轮 CI 中，macOS 15.8.3 arm64 能从 DMG 复制、完成首启和重开九步并移除临时副本，但 signature_integrity 为 false。原配置只有可执行文件的临时签名，未完整签入应用包资源。该版 DMG 不用于交付。
- V7-06 使用 Tauri CLI 2.13.1 的 APPLE_SIGNING_IDENTITY=- 为整个测试包执行临时签名。在 scripts/verify_package.py 中加入严格校验失败即中止。actionlint、Python 编译、ruff 和 11 项单元通过。8c4bdcd 完成本机 GNU 交叉包、Linux 断网首启、团队 TLS 及独立部署归档校验。下一步运行更新后的原生 CI、第五轮性能与本地全量回归。

### 原生安装检查与跨平台计量

- 6b25a0e 的 macOS 整包临时签名、严格校验和卸载通过。Windows 已安装到含中文及空格的路径，首启自检停在第 5 步，未交付本轮安装包。GitHub 的线上检查连续两轮九项均有真实入库，RSS 各隔离一条。现让检查器输出隔离记录的行号和错误码，不输出正文。
- 09:23 UTC 复核 GitHub 完整分页与历史，含初始签名上传共 36 条，只有 User FLAMINGOFF。09:25 UTC 本地完整回归 86 项 Rust、11 项 Python、6 组界面、34 项团队 API 及文件契约通过。第五轮基准 380 次计时达标。
- 将安全简报页上 50 ms 的轮询延迟至 15.1 秒，可复现相同的第 5 步超时。此时简报已呈现。该模拟不能单独证明远端 Windows 的具体原因。改用 DOM 更新事件、初始列表状态和到期复查，保留 15 秒限时，增加报告摘要格式、探针编号和原生耗时检查。npm run test:installation 连续五轮首启与重开通过。两端原生试装各要求两个独立资料目录，总计四次启动，卸载后验证两份数据库仍在。
- 新增只读的容量工作流，修正 Windows 用例中的路径分隔符和可执行文件后缀，记录 Chromium 版本和处理器。复算第五轮原始数据得到相同结果。actionlint、clippy、Python 单元、Prettier、快速入门通过。下一步执行完整回归、原生试装与双平台性能测量，重新对照远端交付。

### 原生计量环境

- f25cee5 完整回归通过。86 项 Rust、11 项 Python、含原生检查脚本在内的 7 组界面、34 项团队 API、迁移与恢复、PDF 和交接通过。311 个文件与源码 ZIP 逐字节一致，差异重建和完整 Git 包通过。首次查询时 37 个远端提交全部已映射，统计尚为 36。
- 只读性能作业 164491324780 的 macOS 镜像在同步已预装的 Rust 1.94.0 时因 bin/cargo-clippy 冲突中止，未进入样本生成。改为在运行器临时目录单独安装锁定的 Apple Silicon 工具链。性能与验证工作流各自按路径触发，文档和验收快照的更新不重复构建。actionlint 与 11 项 Python 测试通过。继续执行原生试装和性能全量测量。

### Windows 并发复查

- 76c1c37 的 Apple Silicon 原生安装、两份资料的首启和重开、严格临时签名及卸载检查通过。第三轮 Windows 在导出预览处中断。第四轮 Windows 第一份资料首启和重开成功，第二份在取回简报时超时，未交付该安装包。来源四次均为 9/9 有新增，后两次 RSS 的隔离记录为第 21 条 oversize_item。
- 在隔离的安装自检模式记录固定操作名、状态、界面信号与耗时，不保留请求参数和结果正文。新增 parallel_views，分别在持有和未持有额外数据库连接时重叠调用六个桌面操作。Linux 运行 36 轮并验证相同预览和单份报告。断网 WebView 的首次及再次启动、release clippy、两项并发测试通过。将同一并发测试纳入 Windows 检查。
- Linux 第六轮 380 条记录通过。macOS Apple M1 虚拟机 7 GiB 实测检索 P95 为 531.435 ms，超过 500 ms 目标，其余四项达到目标。命中所有记录的中文短词开销最高。下一步保持用例和数据量，优化短词检索并复测。

### 短词检索与详情读取

- 在同一份十万修订基准库检查 25 条“维护”检索。第四轮 GitHub Apple Silicon 作业中它们占用最久的六个检索样本。用 SQLite 对照按最新顺序取回含预读的 51 行，原查询热读约 134 ms，分段处理后约 0.7 ms。此项仅计查询。实测桌面渲染另按完整 380 条流程计量。
- 对无筛选的当前一到两字检索，按原排序和游标先检查四倍页长。在相同语句内，未凑齐下一页判断所需的记录时继续查所有修订。用 137 个事件的逐页正反序对照，验证高频、稀少、无匹配、旧修订、字面符号、多条件和历史时点。release clippy 和 14 项 Rust 针对测试通过。
- 最新详情与时间线共享结果。新增桌面回归在旧前端观测到两次 LM-017 读取，修正后一次。快速入门、安装脚本、界面端到端、两种语言、受控模型和性能烟测通过。保留回放时的独立历史请求。性能工作流覆盖受影响源码的变化。
- 090a107 的 macOS 试装、两份资料首启和重开、卸载及源码回归通过。此次线上入口 8/9 成功，GitHub 公告接口返回 403。前四轮该接口成功。继续复核 Windows 的原生诊断和两端完整计量。

### 工作区连接与可复算计量

- Windows 作业 164496329512 的第一份资料首启和重开成功。第二份资料同时有详情和列表请求返回 storage。独立 parallel_views 在两个模式各发出 36×6 个请求，不保留连接时第 7、8、18、21 轮的所有操作都遇到 storage，保留连接时 216 个请求全部成功。轮号从 0 起算。
- 在应用层为当前工作区和仍有在途请求的工作区保留空闲连接，所有命令仍各自校验与读写。切换、回到选择页、目标删除和退出时释放。新增工作区标识复核、在途后台任务和连接释放测试。release clippy 和针对性 31 项 Rust 测试通过。再执行 8 遍并发、释放及删除测试通过。Windows 只读 CI 增加到三遍。
- a962cac 第七轮 Linux 完整计量使用同一种子预建的合成库，380 条复算通过，检索 P95 从 223.573 降至 99.997 ms。第一轮 Windows 计量达到五项目标。scripts/performance.py --verify 用 Python 标准库复核数量、数据规模、场景、输入类型、耗时和原始统计，七轮 Linux 及首轮 Windows 通过，正确识别 macOS 第四轮检索超标。actionlint、ruff、14 项 Python 单元通过。
- 用 a962cac 重建服务和部署包。解压后重新装载镜像，执行迁移、HTTPS、匿名 401 与独立实例恢复，摘要一致，拒绝覆盖已有库。312 个源码文件逐字节比对、补丁重建和 Git 包独立克隆通过。下一步推送并核验新提交，执行双端试装、完整性能与回归测试，重建交付归档。

### 两端安装复核与详情计时

- 753bb67 只读验证工作流 53123212364 三项通过。分别下载并核对 Windows x64 MSVC 安装程序和 macOS arm64 DMG。每端两份独立资料均通过安装、首启、重开、9 步离线检查及卸载保留数据。Windows 两种连接条件各 36 轮并发六项请求，连续三次均通过。macOS 临时签名完整，无 Developer ID 或公证票据。Windows 未签名。
- 同一提交在 Linux 通过 91 项 Rust、14 项 Python、7 组界面、34 项团队 HTTP 操作、重放、部署、恢复、断网原生启动、交换和文件格式检查。离线 380 条基准达标。2027-01-01 10:24 UTC 核对默认分支 41 个提交，所有新增作者和提交者均映射到 FLAMINGOFF，贡献者全页为唯一 User FLAMINGOFF，41 次。第六次来源检查 8/9 通过，GHSA 直连在地址检查时中止。代理单独取回 HTTP 200 并入库 100 条。
- Mac 检索 P95 改善到 304.454 ms，详情 P95 为 351.730 ms，超过 350 ms。复用语言和时区对应的两种格式器，时间线展开后按时间戳一次分组转载，不再逐条扫描所有修订。补测工作区语言与时区切换以及 WebView 时区库缺项时的 ISO UTC 显示。
- 保持完整点击、内容核对、两帧绘制和门槛，补充受信指针到 IPC、往返和绘制记录。Linux 同一合成库每次 320 条界面计时，前后目标逐条相同。请求前中位数从 2.2 降至 1.8 ms，完整详情中位数 100.168 与 100.136 ms，P95 100.893 与 116.558 ms。两组诊断不代替全套测量。15 项 Python、actionlint、格式、编译、语言、端到端和小规模计时通过。下一步对新提交重新执行完整计量、回归、原生安装与交付审计。

### 来源退避、本机模型实测与双语诊断

- c45c125 的 53125552550、53125552492 五个作业全部通过。两端重新安装、首启、重开和卸载，核对包内程序、许可和原生记录。macOS、Windows 各复算 380 条，五项目标均满足。详情 P95 分别为 348.054、101.113 ms，前者余量小。Linux 同一提交 91 项 Rust、15 项 Python、界面、服务、报告和交换回归通过。线上第七轮 8/9 通过，GitHub 公告 HTTP 403。
- 对 api.github.com 仅在 403 伴随明确等待时间或剩余额度为零时按限流处理，兼顾服务端时钟。普通拒绝访问和其他站点保持独立。调整任务重试反馈，避免异常长等待值泄漏到调度器。新增头字段、时钟、超界与队列回归。
- 使用本地 llama.cpp 和公开 Qwen3 0.6B Q4_K_M 在两组虚构资料上做真实推理。初测暴露引用编号错写、把受影响起点当修复版等问题。本机请求限制可选引用和变化类型，明确四项任务要求。逐句核对引用、版本与平台条件，拦截交换版本和模板回显。工作树实测八次生成中六次通过校验并验证缓存，两次隔离，均未自动更改任务。未使用付费接口。已加入独立实测脚本，与固定响应的协议测试分开。
- 导入、团队操作及其余错误共用 200 对双语提示，保留行号和安全的错误码。测试覆盖后端字面错误码、重复键和两种语言的错误行预览。cargo clippy 全部目标、Rust 针对性 46 项、Python 17 项、actionlint、格式和前端编译通过。下一步从干净提交复测本机推理、完整回归、两端原生试装和三平台计量，重建部署包并核对最终交付。

### 构建 4c46eb1 的最终复验

- GitHub 只读工作流 [53128776656](https://github.com/FLAMINGOFF/Argus/actions/runs/53128776656) 的源码、Windows、macOS 全部通过。[53128776603](https://github.com/FLAMINGOFF/Argus/actions/runs/53128776603) 两项容量作业通过。下载后逐项核对工件摘要、压缩包和包内程序。保留此前七轮试装及早期失败记录。
- V1 至 V6、V7-01 至 05 和 V7-08 复跑通过。99 项 Rust 测试、17 项 Python 单元、7 组界面、34 项团队 HTTP 操作通过。另核对 SC-042、通用样例、报告、交换、异常输入、加密备份、撤权、进程中断和恢复。见 [回归输出](docs/evidence/regression.txt)和[命令](docs/testing.md)。
- 本轮 CI 直连九个公开入口各一页全部入库，CISA RSS 保留 29 条并隔离超长的第 21 条。全新本机 llama.cpp 进程执行 8 次生成，7 次通过并逐条验证缓存和引文，1 次依据不足被隔离。未授权的工作区没有分析命令。未发起收费调用。
- V7-06、07 已分别在 macOS 15.8.3 arm64 和 Windows Server 2025 x64 完成，含中文及空格的路径、首启、演示、检索、导出、重开及卸载保留应用数据。两端各两套独立资料。macOS 严格临时签名通过，未作 Developer ID 签名或公证。Windows 未签名。另在 Debian 13 无网络容器内用实际 WebKitGTK 窗口验证启动和重开。
- 解压团队 ZIP，核对 6 层镜像、81 个摘要、79 份构建和部署输入，重新载入镜像。迁移、HTTPS、匿名拒绝、独立 PostgreSQL 恢复和拒绝覆盖均通过。三平台各 380 条计量通过，历史超限、环境及内存记录见[完整报告](docs/performance.md)。macOS 详情 P95 为 342.003 ms，接近 350 ms 上限。
- V0-08、09 与 V7-09 最终构建复核通过。11:24:58 UTC 核对 GitHub 默认分支 main 的 43 个提交。初始网页上传签名有效，新增 42 次提交的作者和提交者均映射到 FLAMINGOFF。含匿名条目的全分页只有 User FLAMINGOFF，贡献数为 43。见[逐条核验](docs/evidence/github-build.txt)。安装与容量测试结束后只更新交付资料。最后一笔文档提交、远端收件及统计刷新记录随交付包单独提供。

### 7.0.0 后的仓库整理

- 从 `296583f` 同步完整历史。删去两份一次性启动说明，首页和手册直接使用验收目录的同一批截图。设计正文、带图 PDF、三份验收表和原始证据保留。程序、安装包与部署输入没有变化。
- 将仍需校验的 10 份基准文件列入 [acceptance/SHA256SUMS](acceptance/SHA256SUMS)。编号、模板与摘要由 `python3 scripts/check_acceptance.py --history` 一起核对。两份 Schema、五个回放时点及引文范围随 `python3 -m unittest discover -s tests` 执行。早期日志和实测表保留原版本的命令。
- 核对 72 个编号、120 份证据，20 项 Python 单元测试、OpenAPI 和工作流检查通过。`cargo test --locked -p argus-domain --test replay` 三项通过。`python3 tests/replay_contract.py` 的 12 条业务记录与归档逐字节一致。

### 界面重新设计

- 从 `7570722` 起重做个人版和团队版的全部页面，取舍见[界面决定](docs/decisions/009-interface.md)。Rust、迁移和契约没有改动。新增的运行依赖只有 @fontsource/commit-mono 6.0.3，许可清单与声明已重新生成，`python3 scripts/licenses.py --check` 通过。
- 7 组界面测试在未修改的测试文件上全部通过，包括 `test:languages`、`test:quickstart`、`test:sources`、`test:models`、`test:installation`、`test:e2e` 和 `python3 tests/team_desktop.py --ui`。20 项 Python 单元测试、`python3 scripts/check_acceptance.py --history`、Prettier 检查与前端编译通过。
- 用一次性脚本逐页检查文字重叠、截断和对比度，覆盖浅色与深色、中文与英文，以及 1440、1180、900、390 像素宽和 560 像素高的窗口。修正了 390 像素下版本表的状态列被截断、优先级标记压住资产名、两处对比度略低于 4.5:1，以及 1024 像素以下详情没有占满单列的问题。
- 修正快速搜索打开后焦点停在关闭按钮、无法直接输入的旧问题。对话框关闭后，焦点回到打开它的按钮。`test:e2e` 改为打开后直接键入，修正前在这一步失败，修正后 7 组界面测试再次全部通过。
- 在同一份十万修订合成库上用 `apps/desktop/tests/performance.mjs` 前后各量一遍。中位数依次为旧界面、新界面：冷启动 572.6、522.7 ms，检索 66.3、50.0 ms，详情 100.1、100.1 ms，图谱 191.2、217.6 ms。详情 P95 为 100.4、100.5 ms。这组数据来自 Linux 开发容器，不替代三平台的完整计量。
- 用 `npm run tauri -- build --no-bundle --ci` 编译 Linux 桌面程序，在断网的 WebKitGTK 2.52.6 窗口中完成首次启动和重开各 9 步自检。另在 WebKitGTK 中逐页核对 24 个画面的浅色、深色和窄窗口布局。
- 首页与手册改用 [docs/images](docs/images) 中的当前截图。`docs/evidence/ui` 保留 7.0.0 验收时的画面。
- 提交 `5014549` 的[原生构建](https://github.com/FLAMINGOFF/Argus/actions/runs/53159077798)通过。macOS 15.8.3 arm64 的 DMG 和 Windows Server 2025 x64 的 NSIS 安装程序各用两份资料完成安装、首启、重开和卸载，每次启动都通过 9 步自检。DMG 的 SHA-256 为 `f693b20cdd8bc36f8c08914dc0bad7ad8ff7a6a07b777242c5aa6c2919cb9492`，安装程序为 `736a1904b08017a79977b3f3426058119c6e513c58fbe232598f0ee5cf3e7898`。
- 同一提交的[离线计量](https://github.com/FLAMINGOFF/Argus/actions/runs/53159108713)在两端均未超过原定上限。冷启动、检索、详情、图谱的 P95 在 macOS 上为 918.9、228.8、346.6、509.5 ms，在 Windows 上为 539.9、83.6、101.4、263.0 ms。macOS 详情的上限是 350 ms，余量很小。改动前最近三次由近及远为 342.0、348.1、351.7 ms，最早一次超限。这项检查以后仍可能偶尔失败。
- 下一步逐页查看 macOS 和 Windows 的实际窗口，并试用读屏软件。`docs/evidence` 中的原生记录仍对应 7.0.0，发布新版本时再更新。

### 打开详情少等一帧

- 合并后 `8f0a8f6` 的[原生构建](https://github.com/FLAMINGOFF/Argus/actions/runs/53173850636)全部通过。[离线计量](https://github.com/FLAMINGOFF/Argus/actions/runs/53173850649)的 Windows 作业通过。macOS 作业第一次没有分到运行器，第二次详情 P95 为 352.4 ms，超过 350 ms 上限，其余各项达标。
- 逐帧跟踪确认，本机查询约 5 ms 就返回，界面却把更新排进后面的任务，先画一帧加载状态，再画详情。`useData` 改为结果一到就更新，所有页面共用。计时测试、样本数和上限都没有改动。
- 在同一份合成库上用原有的 `apps/desktop/tests/performance.mjs` 前后各量一遍。详情中位数从 100.1 降到 66.8 ms，P95 从 100.4 降到 83.6 ms。检索 P95 从 100.2 降到 66.9 ms。冷启动和图谱没有明显变化。数据来自 Linux 开发容器。
- `test:e2e` 增加一项检查，要求详情的结果送达后，在同一轮任务内显示在页面上。修改前在这一步失败。修改后 7 组界面测试全部通过，用开发版构建重跑也没有 React 警告。
- Linux 桌面程序在断网的 WebKitGTK 窗口中完成首启和重开各 9 步自检。24 个画面与上次逐像素比较，只有快速搜索的焦点位置不同，来自前一次修正。
- `capacity.yml` 的触发路径加入 `apps/desktop/src/ui.tsx`，以后改动取数方式会自动重新计量。
- 提交 `e95e119` 的[离线计量](https://github.com/FLAMINGOFF/Argus/actions/runs/53183514966)在两端均未超过原定上限。冷启动、检索、详情、图谱的 P95 在 macOS 上为 743.5、273.0、309.7、502.6 ms，在 Windows 上为 420.8、67.2、84.8、218.0 ms。macOS 详情比合并后那次少 42.7 ms，距上限还有约 40 ms。两端各只量了一次。
- 同一提交的[原生构建](https://github.com/FLAMINGOFF/Argus/actions/runs/53183517299)通过，macOS 15 和 Windows Server 2025 各用两份资料完成安装、首启、重开和卸载。macOS 作业第一次没有分到运行器，重新排队后通过。DMG 的 SHA-256 为 `884e7260546b611c3d78165dade673d39a1b9d94e77088eb57ebc990e99ef75e`，安装程序为 `b5296b2b9e97ee3141c07067876f0999a874a9d1c2c7f0088fb9d09573e88456`。

### 界面回归修复与详情加载

- 基线 `8f0a8f6`，保留[界面设计](docs/decisions/009-interface.md)及可调宽分栏。V1-05、06 与 V4-01、02、04、09 补测同名不同编号、跨年证据、回放和异步搜索。修复回车二次激活、旧结果误选、组合输入、键盘焦点、窄窗导航及 Esc 丢失笔记草稿。V7-04 的审计表补充键盘焦点和区域名称。
- 第 21 章。基线 [macOS 复测](https://github.com/FLAMINGOFF/Argus/actions/runs/53173850649/job/164673335955) 的详情 P95 为 352.445 ms，超过 350 ms。选择公告时复用未变的列表行。详情只返回分析区所需的模型选项，按公告和回放时间检查是否已有分析记录，省去空历史和完整设置的后续请求。V2-01 至 04 的模型授权与预算检查保留，未改迁移、团队协议和性能门槛。见[桌面命令](docs/api.md)。
- 本地按[验证手册](docs/testing.md)执行。Clippy、100 项 Rust 测试、20 项 Python 测试、34 项团队 HTTP 操作、个人与团队界面回归通过。对照合成工作区及加密备份，三套前端导出的 36 份文件分组逐字节一致。另用 Linux WebKitGTK 复测快速搜索的三个回车入口。检查 770 个个人和 104 个团队布局，无整页横向溢出。
- V7-06、07、09 以候选提交的原生试装和计量作业为准。安装自检增加了输入法组合与回车默认动作断言。自动派发的事件不能覆盖所有系统输入法和读屏软件。原有 72 项验收记录仍指向当时实测的构建。
- `8ee8a87` 的[双端试装](https://github.com/FLAMINGOFF/Argus/actions/runs/53246562067)通过。[macOS 首轮](https://github.com/FLAMINGOFF/Argus/actions/runs/53246564446/job/164893882867)详情 P95 为 391.668 ms，100 次中有 11 次超过 350 ms。IPC 往返中位数 5.55 ms，响应到两帧后 P95 为 249 ms。保留此次失败和完整计时口径。
- 再次优化时将证据、任务和模型选项放进同一 SQLite 读事务。列表与详情分别布局，筛选时复用详情，首次打开详情收到响应后同步提交。刷新仍按原有调度执行。本地 Chromium 对照 100 个不同编号，响应到目标编号、任务和引用出现在 DOM 中的中位数从 10.1 降至 1.3 ms。该分段不含实际绘制与点击控制器开销。完整性能结果以原有容量工作流为准。

### 合并详情显示优化

- 合并 [PR #2](https://github.com/FLAMINGOFF/Argus/pull/2) 的即时显示、同一轮任务内的详情断言和性能检查触发路径。保留 `8a1d7c5` 的键盘操作、禁用查询、过期响应拦截和详情快照。首次取数和搜索结果到达后立即显示，已有内容的普通刷新仍交给 React 调度。
- 验证使用 `npm run test:e2e` 中的详情时序断言和导航回归。桌面安装和离线计量以合并提交的两端工作流为准，保留原样本、计时方式和上限。
