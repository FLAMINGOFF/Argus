# Argus

Argus 是一款可离线运行的中英文安全情报桌面应用。导入一份公告和一份软件清单，就能核对哪些版本受影响。厂商更正公告后，可以看到哪些任务需要重开，也可以退回原来的时点检查当时的依据。

Match security advisories to your software inventory and SBOMs, replay changes, and verify fixes. Works offline on Windows and macOS in English and Chinese.

[中文手册](docs/manual-zh-CN.md) · [English quick start](docs/quickstart.md) · [构建与试装](docs/build.md) · [团队部署](deploy/README.md) · [验收结果](acceptance/results.csv) · [交付清单](docs/DELIVERY.md)

![虚构公告 SC-042 在 12 月 29 日 08:30 的回放，macOS 需要升级，Windows 已满足](docs/images/replay.png)

## 第一次使用

安装受信任的对应平台构建。打开应用，点 **体验演示**。演示使用独立数据库和固定时钟，直接进入 SC-042 第二版生效时的只读回放。选择左侧第一个时点，检查两端的 4.8.3 为什么当时都符合要求。点 **返回最新** 可看到 Mac 新清单已验证。

要练习导入，创建本地工作区。打开 **导入资料**，依次选择下表中的文件，每次先预览再确认。练习资料均为虚构内容，无需联网、模型、密钥或团队服务器。

|文件|资料格式|可以核对的结果|
|---|---|---|
|[01-advisory.json](examples/quickstart/01-advisory.json)|厂商公告 · JSON|一条 Linux 公告，尚无本机命中|
|[02-inventory.csv](examples/quickstart/02-inventory.csv)|设备清单 · CSV|lab-red 待处理，lab-blue 已满足，lab-green 待核实|
|[03-follow-up.csv](examples/quickstart/03-follow-up.csv)|设备清单 · CSV|lab-red 已验证，另外两台均在受影响区间外|

在 **处置任务** 点开 lab-red，查看两次清单记录和版本边界。重导第二个文件，旧记录不会覆盖更新的实测版本。应用只给出核对依据，安装补丁由你决定和执行。

## 可以用它做什么

- 从 KEV、EPSS、GitHub、CVE、NVD、OSV、arXiv、RSS、Atom 和获许可的文件收集证据。保存修订、转载关系和首次获知时间。各入口的连接状态见[来源实测](docs/source-checks.md)。
- 合并查询公告、资产和任务。支持设备清单、CycloneDX、SPDX、npm、Cargo 与 uv 锁文件。可按来源、产品、关键词和日期筛选，回放历史并核对图谱上的每条关系。
- 在本地做模板简报或选择已授权的模型，逐条展开引文、比较分歧。支持中文 PDF、DOCX、Markdown、受限 STIX 2.1 和 Aether 文件夹归档。
- 个人资料保存在本机，可创建加密备份。团队服务独立部署，通过系统浏览器登录，使用成员权限、独立审批和审计。个人工作区不会自动上传。

|启动页|今日概览|
|:---:|:---:|
|![启动页，三个入口后面是一圈会跟随指针的孔雀翎眼](docs/images/launcher.png)|![今日概览，按优先级列出未结事项和最近判断](docs/images/today.png)|
|**证据图谱**|**深色外观**|
|![SC-042 的一跳关系，实线已确认，虚线需核对，点线已被取代](docs/images/graph.png)|![深色外观下的情报流和一条公告的详情](docs/images/dark.png)|

截图中的厂商、产品、设备和公告均为虚构。

## 开发与检查

个人版采用 Tauri 2、React、TypeScript、Rust 和 SQLite FTS5。开发需要 Rust 1.94、Node.js 24 和对应平台的 WebView 构建环境。按[平台说明](docs/build.md)安装依赖后，从仓库根目录执行下列命令。

~~~sh
cd apps/desktop
npm ci
npm run tauri -- dev
~~~

以下为离线回归的主要入口。先构建前端再测试整个工作区。完整步骤和依赖见[验证手册](docs/testing.md)。

~~~sh
(cd apps/desktop && npm ci && npm run build)
cargo test --locked --workspace
(cd apps/desktop && npm run test:quickstart && npm run test:e2e)
~~~

|目录|内容|
|---|---|
|[apps/desktop](apps/desktop) · [apps/server](apps/server)|桌面程序、原生能力和可选的 Axum 服务|
|[crates/domain](crates/domain) · [crates/application](crates/application)|纯规则与时点回放、存储、导入、模型、调度、研究和导出|
|[migrations](migrations) · [contracts](contracts)|SQLite 和 PostgreSQL 迁移、JSON Schema、[团队 OpenAPI](contracts/team-v1.openapi.yaml)|
|[examples](examples) · [tests](tests) · [scripts](scripts)|合成样本、界面和服务契约测试、打包与验证工具|
|[docs/decisions](docs/decisions) · [docs/evidence](docs/evidence) · [docs/images](docs/images)|技术取舍、可复核的测试记录和构建检查、当前界面的截图|

## 发布资料

7.0.0 已在 [macOS Apple Silicon](docs/evidence/native-aarch64-apple-darwin.json) 和 [Windows x64](docs/evidence/native-x86_64-pc-windows-msvc.json) 上完成原生试装、重开和卸载测试。macOS 应用为临时签名，未作 Developer ID 签名和公证。Windows 安装包未签名。测试包只适合受控环境。使用前核对[交付清单](docs/DELIVERY.md)的 SHA-256。应用未启用静默更新，不代你开通任何付费服务。

- [数据处理、备份和回退](docs/data.md) · [接口](docs/api.md) · [已知限制](docs/limits.md) · [更新记录](CHANGELOG.md)
- [设计规范](Argus-Design-zh-CN.md) · [带图 PDF](Argus-Design-zh-CN.pdf) · [需求映射](docs/requirements.md) · [验收矩阵](acceptance/verification.csv)
- [性能及原始样本](docs/performance.md) · [实施记录](PROGRESS.md)
- [验证手册](docs/testing.md) · [公开来源实测](docs/source-checks.md) · [本机模型实测](docs/inference.md)
- [第三方许可和来源](THIRD_PARTY.md) · [依赖版本与完整性](licenses/dependencies.tsv) · [第三方声明](licenses/THIRD-PARTY-NOTICES.txt)
