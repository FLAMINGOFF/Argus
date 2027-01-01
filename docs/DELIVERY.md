# Argus 7.0.0 交付核对

2027-01-01 UTC · [使用手册](manual-zh-CN.md) · [安装与卸载](build.md) · [服务部署](../deploy/README.md) · [适用范围](limits.md)

应用和镜像使用 [91a5ad23a4dbcd2779a5a53a4df2157fce44d6fa](https://github.com/FLAMINGOFF/Argus/commit/91a5ad23a4dbcd2779a5a53a4df2157fce44d6fa)。构建时已跟踪输入无修改。文档、运行证据、验收工具和构建工作流可在后续提交更新。交付归档附有独立校验清单，源码 ZIP 由 Git 快照生成，排除用户目录、生成缓存和秘密文件。未发布 GitHub Release。

## 运行产物

安装前先验证整包摘要。以下安装和服务文件在交付归档中单列，未提交到源码树。测试包未使用发布证书。生产部署需另行确认身份提供方、证书、数据许可和备份策略。

|文件|字节|SHA-256|检查结果|
|---|---:|---|---|
|Argus_7.0.0_x64-setup.exe|13794427|f9c8bd3bf46c0f931d2d93448774a70142d0c9e349dd0ef9fe2bfd9968942d92|[GNU 交叉 NSIS](evidence/native-x86_64-pc-windows-gnu.json)，未签名。7-Zip 解包并检查应用和加载器架构、变更标记、许可|
|Argus-7.0.0-team-linux-amd64.zip|41111525|38138df1c6dc11f2e2d9623081a0f386d1e96a415c53ba34c8c6ef828b9b8828|[部署归档](evidence/team-archive.txt)，镜像、配置、迁移、OpenAPI、构建输入及许可共 81 项，已解压和复核|
|argus-team-7.0.0-linux-amd64.tar.gz|34405173|305cbe1caa55c2cc2630f21a104829870025ea841837c28c5713da94bdab9b2d|[部署包内的镜像](evidence/container.txt)，6 层，运行用户 10001，镜像未签名|
|Argus-7.0.0-linux-x64-test.tar.gz|15651019|773c864c8238a9d8da641a6f3d20cdf2ccfedb3f4b94c5df093e7a1db9ff6483|[附加测试程序](evidence/linux-archive.txt)，Debian 13 x64，未签名，依赖 GTK 和 WebKitGTK|

服务镜像标识为 sha256:0f8be9ca34ddc1e0c48c790962c6b4fe3fca6687f8d498a15b9e3e299d4c21e1。同一主机下测试了无特权运行、单独数据库角色、HTTP 和受证书保护的 HTTPS。数据库和 Caddy 的固定版本镜像需单独取得。OIDC 联调使用合成签发方。[备份与恢复](evidence/team-contracts.txt)在测试实例进行，生产身份和配置未使用。

本机构建环境为 Debian 13 amd64、Rust 1.94.0、Node 24.22.3、npm 11.19.1、Tauri 2、NSIS 3.11 和 Docker 29.9.2。详情见[构建记录](evidence/build.txt)、[依赖清单](../licenses/dependencies.tsv)和[第三方声明](../THIRD_PARTY.md)。[Linux 断网自检](evidence/native-linux-container.json)覆盖真实 Tauri WebView，首次打开和再次启动均完成 9 步自检，另以 SQLite 和 PDF 校验持久化。

## 验收依据

[原始用例](../acceptance/verification.csv)和[运行记录](../acceptance/results.csv)按 id 关联。后者含实际观察、命令、环境、时间、提交、证据路径及未通过原因。执行环境及准备步骤见[验证手册](testing.md)。检查工具只校验编号、引用、提交和数据格式，不能代替对真实通过条件的判断。

- 应用回归通过 84 项 Rust 测试、11 项 Python 单元测试、6 组界面流程、34 项已记录的 HTTP 操作。另跑离线原生检查、容器、回放、PDF 子进程、性能和交换校验。以上测试数量与 72 个基准验收项分开统计。
- [回归日志](evidence/regression.txt)保留 Python、Rust、界面、服务、文件与独立读取器的输出，省略依赖编译行和机器上的仓库绝对路径。界面测试使用真实前端产物与应用核心，浏览器和原生窗口的结果分别列出。
- [分批回放](evidence/replay.jsonl)包括 SC-042 四个主线时点、08:27、独立 M1、补录 4.8.3、Linux 五个边界值、优先级及虚构 ASD 导入。领域测试另跑 5040 种排列和重复。
- [交互截图](evidence/ui)和[图谱录屏](evidence/ui/graph-budget.mp4)来自合成资料。示例可打开 [PDF](evidence/samples/reports/Argus-2026-12.pdf)、[DOCX](evidence/samples/reports/Argus-2026-12.docx)、[Markdown](evidence/samples/reports/Argus-2026-12.md) 及[文件交接](evidence/samples/exchange)查看。TraceGraph 7.0.0 经实际导入模块读取。Aether 验至文件夹和索引协议，未打开其原生应用。
- [性能](performance.md)四轮各 380 项计时。候选在受控 Linux 上达到全部五个阈值。冷启动、检索、详情、图谱 P95 依次为 918.478、211.010、100.675、242.534 毫秒。20 批万行导入最慢 11259.394 毫秒。
- [来源验证](source-checks.md)区分内置直连、出口代理和离线样本。模型测试采用受控回环 HTTP 与模拟计费，未调用真实收费服务。团队端提供授权预览和预算配置，不执行云端推理。

## 交付状态

仓库为 [FLAMINGOFF/Argus](https://github.com/FLAMINGOFF/Argus)，默认分支 main。[起始审计](evidence/baseline.txt)和[交付前复查](evidence/identity.txt)确认原始签名提交 6ef5a51d06ed08e4bfa38311a9e04b62e3adc8c1、登录账户、分支规则、本地原始身份和全页贡献者。GitHub 网页的 web-flow 提交者仅见于该原始签名记录。全部新增提交只允许 FLAMINGOFF 作为作者与提交者。

本次快照用于第一次验收交付。远端新增提交的映射、收件 SHA 和贡献统计待推送后复查。Windows 交叉包未在 Windows 上试装。Linux 环境无法生成 Apple Silicon DMG，也无法完成 macOS 原生安装与公证检查。两个平台均提供原生构建与检查脚本，实际情况以同批次交付报告和安装记录为准。
