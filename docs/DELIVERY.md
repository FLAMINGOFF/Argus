# Argus 7.0.0 交付清单

[代码仓库](https://github.com/FLAMINGOFF/Argus) · 默认分支 `main` · 2027-01-01 UTC

**请先按系统选择安装包。** 这是受控环境的测试构建。macOS 应用使用临时签名，未作 Developer ID 签名或公证。Windows 安装包及应用均未签名。请核对可信来源、字节数与 SHA-256，并遵守系统安全策略。[安装和卸载步骤](build.md) · [中文手册](manual-zh-CN.md) · [English quick start](quickstart.md)

以下程序均由 [4c46eb103bd738f832ffbf0a178e11f1c7408bbd](https://github.com/FLAMINGOFF/Argus/commit/4c46eb103bd738f832ffbf0a178e11f1c7408bbd) 构建。构建后只更新文档、验收记录和证据。最终源码 SHA 和完整归档的校验值见交付文件所附清单。源码仓库不保存安装程序或数据库。

## 安装与部署文件

|用途及文件|字节|SHA-256|
|---|---:|---|
|Apple Silicon · `Argus_7.0.0_aarch64.dmg`|15136459|`7c320a8ce43726bc80e49d9ad6a773a9ef904de72ef029d77bac1b9db45f4d72`|
|Windows x64 · `Argus_7.0.0_x64-setup.exe`|11192132|`05e65f61a6d33b809dbcf5313e7b0bed238655fd460383104fa4c3bb3c14fe87`|
|团队部署 · `Argus-7.0.0-team-linux-amd64.zip`|41120377|`8a6451b7a8190a589943f7db4b682ebbdf28017eca983dd113812209e86752be`|
|部署包内镜像 · `argus-team-7.0.0-linux-amd64.tar.gz`|34407719|`9c97e5b5d6af687106145556e14d4f514a67f095c7c2809002094add80b88b48`|
|附加 Linux 测试程序 · `Argus-7.0.0-linux-x64-test.tar.gz`|15671518|`704a1f8e7d115cd6efb74b5c7ebeb9658e0d4e2f69ca61253e7f386753ef4205`|

### 原生环境实际运行

[构建与验证作业](https://github.com/FLAMINGOFF/Argus/actions/runs/53128776656)在三台不同的运行器上通过。见[运行编号、工件摘要及时间](evidence/ci-run.json)、[工作流权限检查](evidence/ci-config.txt)和[独立解包核对](evidence/native-crosscheck.txt)。两端编译器为 Rust 1.94.0，Node 24.24.0，Tauri 2，使用 [Cargo.lock](../Cargo.lock) 与 [package-lock.json](../apps/desktop/package-lock.json)。程序标识为 `io.github.flamingoff.argus`。包内 4 份许可与依赖声明和 Git 内容一致。

每个平台各创建两套独立资料。每套执行首启与重开，均完成 9 步，包括演示、回放、返回最新、检索、生成简报与导出。退出后独立检查 SQLite 8 的外键、完整性和数据计数。每套有 5 个修订、4 条组件记录、1 个主事件、2 个任务、1 份报告及 1 项导出记录。自检用指定目录保存文件，未调用原生保存对话框。下表为自检脚本的步骤耗时，含导出，与容量测试的冷启动指标分开。

|原生记录|环境及路径|第一套首启 / 重开 ms|第二套首启 / 重开 ms|卸载结果|
|---|---|---:|---:|---|
|[macOS](evidence/native-aarch64-apple-darwin.json)|15.8.3 arm64，只读挂载并复制应用到含中文及空格的临时路径|4041 / 2808|2886 / 2852|移除临时应用，两个数据库保留|
|[Windows](evidence/native-x86_64-pc-windows-msvc.json)|Server 2025 x64，MSVC，NSIS 当前用户安装，路径含中文及空格|1055 / 365|1460 / 318|卸载后两个数据库和无关标记文件保留|

- macOS 目标最低版本为 12.0。本次严格检查了应用包签名和资源，发现的是临时签名，未附公证票据。Windows 的 NSIS 引导程序为 x86，应用为 x64，依赖 WebView2。额外的[三遍并发测试](evidence/windows-overlap.txt)在两种连接条件下各完成 36 轮，每轮同时发起六项读取或生成操作。
- 两端试装关闭了应用联网和模型，运行器本身能联网。另在无网络、只读根文件系统的 Debian 13 amd64 容器中使用 WebKitGTK 2.54.5，通过一套资料的[真实窗口首启和重开](evidence/native-linux-container.json)。[Linux 包](evidence/linux-archive.txt)未签名，依赖 GTK 与 WebKitGTK，不提供云端凭据存储。
- [早期 GNU 交叉检查](evidence/native-x86_64-pc-windows-gnu.json)仅作结构对照，未随本次安装程序交付。其提交为 `8c4bdcd77060a6dd7e9b7036a8936a52f2843a9b`，同名文件 Argus_7.0.0_x64-setup.exe 为 13796285 字节，SHA-256 为 `4b1252b8563ac67124647b8b1e7db3b119be79d3d61c287f9f7cd286b3b2f64d`。请以本页首表的 MSVC 包为准。

### 团队环境

按照[部署手册](../deploy/README.md)使用 Linux amd64。ZIP 包含应用镜像、Compose、TLS 配置、数据库工具、迁移、[API 契约](../contracts/team-v1.openapi.yaml)、构建输入及许可，共 82 项。PostgreSQL 与 Caddy 镜像另行准备。不要把测试配置或示例域名直接用于真实组织。

- 镜像 `argus-team:7.0.0` 的 ID 为 `sha256:235ed0eb301db3c010a58bc4b493f2aeca4a065aca6de70540fe8ef5dd577c02`。未签名，使用 UID 和 GID 10001。核对了 [6 层镜像、79 份 Git 输入](evidence/team-inputs.txt)以及[包内的 81 个校验值](evidence/team-archive.txt)。
- 从解压目录重新载入镜像，在独立 PostgreSQL 上完成迁移。验证了 API 和数据库健康、按证书检查 HTTPS、匿名请求 401，并在空白实例恢复。摘要和健康响应一致，再次恢复拒绝覆盖。[容器记录](evidence/container.txt)
- 另使用两个含合成数据的工作区验证租户、成员、并发、撤权、审批、审计、报告、恢复和旧会话失效。[服务契约](evidence/team-contracts.txt)包含 34 项 HTTP 操作。身份提供方使用本机替身，未连接生产账号。团队版导出 Markdown，不执行云端推理。

## 验收记录

[需求映射](requirements.md) · [72 项原始预期](../acceptance/verification.csv) · [逐项实际结果](../acceptance/results.csv) · [复验命令](testing.md)

- 72 项基础用例均有命令、环境、UTC 时间、提交和证据。各项依据其声明的条件判定。签名资质、外部服务账号及生产环境未验证部分见[使用限制](limits.md)。
- [全量回归](evidence/regression.txt)通过 99 项 Rust 测试、17 项 Python 单元测试、7 组浏览器流程。另有 5040 种顺序与重复输入、[SC-042 的五个检查点](evidence/replay.jsonl)、独立 Linux 样本、迁移和故障恢复。浏览器回归使用真实 Rust 应用层与临时 SQLite，原生运行独立记录。
- [性能报告](performance.md)列出三平台原始值、P95、中位数和内存。离线生成 10 万修订、2 万组件、30 万边。每端计时 380 次，使用 release 应用核心与 Chromium。各环境规格和早期超标均保留。
- [公开来源](source-checks.md)逐项请求一页，最近一次九个入口均有真实写入。RSS 另有一项超限隔离。[本机推理](inference.md)在两套虚构资料上用 Qwen3 0.6B 生成八次，七次通过校验，一次因版本依据不足被隔离。未使用真实收费接口。
- [文档检查](evidence/reports.txt)覆盖 [PDF](evidence/samples/reports/Argus-2026-12.pdf)、[DOCX](evidence/samples/reports/Argus-2026-12.docx) 和 [Markdown](evidence/samples/reports/Argus-2026-12.md)。[交换检查](evidence/exchange.txt)使用 TraceGraph 7.0.0 实际导入两个单值指标。Aether 按文件夹协议核对 PDF 及旁车，未在目标应用中打开。

### 为什么重做安装检查

[第一轮](evidence/previous-ci/round-1/run.json)的 macOS 应用能启动，但签名没有覆盖完整应用包，现已改为整包临时签名并强制检查。[第二轮](evidence/previous-ci/round-2/run.json)至[第四轮](evidence/previous-ci/round-4/run.json)的 Windows 自检暴露出页面等待和并发访问问题，包含[第三轮](evidence/previous-ci/round-3/run.json)的导出预览中断。现按页面实际内容等待并采集进度。[第五轮并发复现](evidence/previous-ci/round-5/windows-overlap.txt)在没有常驻连接时出现存储错误。应用现保留活动工作区连接，最后一个使用者离开后再释放。此后[第六轮](evidence/previous-ci/round-6/run.json)、[第七轮](evidence/previous-ci/round-7/run.json)及本次两端原生作业均通过。详见[取舍与边界](decisions/0001-boundaries.md)和[工作记录](../PROGRESS.md)。

## 源码与身份

远端为 `https://github.com/FLAMINGOFF/Argus.git`，保留[最初上传](evidence/baseline.txt)的 GitHub 签名和提交者。对 4c46eb1 的[推送前检查](evidence/identity-candidate.txt)与[推送后全历史核验](evidence/github-build.txt)分开保存。截至 11:24:58 UTC，构建提交对应 43 条历史记录，新增 42 次提交的 GitHub 作者和提交者均映射到 FLAMINGOFF。遍历所有贡献者分页并包含匿名条目后，唯一返回项是 User FLAMINGOFF，贡献数为 43。历史上存在[统计延迟](evidence/github.txt)，缓存未覆盖最新提交时不判定已核验。

[构建提交的源码归档复查](evidence/archive-candidate.txt)逐字节比对 317 个文件，以基线补丁还原同一 Git 树，并通过完整 Git 包独立克隆与一致性检查。该快照保留当时尚未更新的阶段验收表。交付包另附更新后的验收表、源码 ZIP、完整历史包、从原始基线起的二进制补丁、最终提交和贡献者复核记录。最终归档与核验发生在文档提交以后，具体 SHA 以交付包所附记录为准。

[第三方授权说明](../THIRD_PARTY.md) · [依赖清单](../licenses/dependencies.tsv) · [第三方声明](../licenses/THIRD-PARTY-NOTICES.txt) · [构建校验值](evidence/build.txt)
