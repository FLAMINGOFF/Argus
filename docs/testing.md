# 验证手册

从 Git 完整检出的根目录执行。基准用例见[矩阵](../acceptance/verification.csv)，逐项实测见[运行记录](../acceptance/results.csv)。使用合成资料及隔离账户。测试驱动不可指向生产数据库、真实用户目录或付费模型。

## 准备

按[构建说明](build.md)安装锁定工具链和 WebView 依赖。以下命令面向 Linux，使用 Bash、Python 3.11+、本机 Chromium 或 Google Chrome。为使截图中的汉字可读，请安装中文字体，Ubuntu 验证作业使用 `fonts-noto-cjk`。保持 Python 断言开启。若浏览器不在 /usr/bin/chromium 或 /usr/bin/google-chrome，使用 CHROME_BIN 指定可执行文件。录屏需要 FFmpeg。测试依赖与个人版运行环境相互独立。

~~~sh
python3 -m venv .venv
source .venv/bin/activate
python3 -m pip install -r tests/requirements-ci.txt
python3 -m pip install psutil==7.2.2 PyMuPDF==1.26.6 python-docx==1.2.0 markdown-it-py==4.4.0 stix2==3.0.2 stix2-patterns==2.1.2
cargo fetch --locked
(cd apps/desktop && npm ci && npm exec -- prettier --check src tests && npm run build)
~~~

## 第一组 · 验收基准、领域与应用

~~~sh
python3 scripts/check_acceptance.py --history
python3 -m unittest discover -s tests -v
python3 -m openapi_spec_validator contracts/team-v1.openapi.yaml
python3 scripts/licenses.py --check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked -- --nocapture --test-threads=1
~~~

- [验收检查](../scripts/check_acceptance.py)核对[基准文件摘要](../acceptance/SHA256SUMS)、72 个用例、空白模板和实际证据。完整检出可加 `--history` 核对提交和跟踪文件。源码 ZIP 或浅克隆请省略此选项。
- [样例测试](../tests/test_fixtures.py)独立检查两份 Schema、SC-042 五个时点和摘要引用。身份单元测试仅用本机模拟数据。7.0.0 的实测记录保留当时的命令，复验当前代码请使用本页命令。
- 领域测试独立读取断言，生产输入只有公告号、产品和 events。测试覆盖 7 条主线输入的 5040 种排列及重复、缺版本分支和不同平台的第二套规则。回放依据观察时刻。
- 应用测试使用真实 SQLite 或显式内存库。子进程在批次、分页和 PDF 发布中途非正常退出，重启后核对游标和完整性。单线程选项只控制测试间的并行度，单项内部仍使用并发线程及子进程。
- 只查某一领域可使用 cargo test --locked -p argus-application --test inventory，替换末项为 [测试目录](../crates/application/tests) 中的文件名去掉 .rs。库内的租约、预算与崩溃用例另用 --lib 运行。

## 第二组 · 界面、文件和通信

~~~sh
cargo build --locked -p argus-application --example ipc
python3 tests/pdf_worker.py
python3 tests/replay_contract.py
(
  cd apps/desktop
  npm run test:languages
  npm run test:quickstart
  npm run test:sources
  npm run test:models
  npm run test:installation
  ARGUS_RECORD=1 npm run test:e2e
)
~~~

[测试宿主](../crates/application/examples/ipc.rs)在临时目录运行真实的 Rust 应用层，使用与正式程序相同的请求类型和数据库。Playwright 运行已编译的前端，通过标准输入桥替代 WebView 传输与原生文件框。它不会连接用户的工作区。PDF 子进程路径回归需要 Linux procfs。截图和图谱录屏输出在 artifacts/ui/。

独立回放测试把已知时点的输入分批送进应用，单独读取检查点对照 SQLite 查询结果。缺版本分支补录 4.8.3，验证仍需处理。另核对五个版本点、缺失信号、KEV 优先级、未安装的高分项目与 ASD 授权本地导入。语言和入门测试涵盖启动、回放、导入练习、键盘操作及保存视图。来源页用受控传输模拟取消和 429。模型页用回环 HTTP 对接本机适配器。付费分支只在 Rust 测试中注入可控响应，核对字段、预留、超时、引用和缓存。安装脚本回归在安全简报页将短计时器推迟到 15.1 秒，另外延迟空列表和报告详情的返回。它检查首启、重开和持久化，运行于 Chromium 与真实应用层。主界面回归还覆盖万行清单取消、研究、归档、恢复和清除。真实网络入口见[来源检查](source-checks.md)，原生窗口及安装由[独立检查](build.md)覆盖。

`npm run test:e2e` 还执行[键盘与导航回归](../apps/desktop/tests/navigation.mjs)。该脚本使用同名公告，分别推迟查询和详情响应，让新请求先完成，核对最终选中项、笔记草稿与请求次数。另测输入法组合事件、焦点归还、窄窗上下滚动、回放抽屉、跨年证据和空分析历史。单独复现可在构建后的 apps/desktop 下运行 `node tests/navigation.mjs`。安装自检在实际 WebView 中另外派发组合与普通回车事件，检查默认动作是否被正确取消。系统输入法和读屏软件仍需单独试用。

## 第三组 · 团队服务

在独立 PostgreSQL 实例上准备名为 argus_test 的空测试库和可以创建临时库的本机测试角色。需使用与实例兼容的 psql、pg_dump、pg_restore 和 OpenSSL。请用本机套接字对等认证或现有受控认证。测试只接受本地 argus_test 连接。下面以 Linux 上已启动的专用实例、当前测试用户和本机套接字为例。若已有空库，跳过 createdb。

~~~sh
createdb -h /var/run/postgresql argus_test
export ARGUS_TEST_DATABASE_URL='host=/var/run/postgresql dbname=argus_test'
cargo build --locked -p argus-server
cargo build --locked -p argus-application --example ipc
python3 tests/team_contract.py
python3 tests/team_desktop.py --ui
unset ARGUS_TEST_DATABASE_URL
~~~

测试进程为每组创建随机名称的库并在退出时移除它自身创建的测试库。若意外终止，先确认测试实例和所有者再由管理者处理残留。回环 OIDC 测试提供方使用临时签名密钥，无真实组织账号。HTTP 测试使用真实服务进程，校验所有文档操作、错误响应、撤权、并发、预算和审计。恢复至另一个空库并检查排序摘要和旧会话失效。界面检查覆盖登录回调、团队切换和成员操作。TLS、只读镜像和独立卷演练见[部署手册](../deploy/README.md)。

## 第四组 · 文档、交换与容量

选择尚不存在的输出目录。本地安装 LibreOffice、中文字体和上一节列出的 Python 验证工具。LibreOffice 的转换结果放在另一目录，避免与程序导出的 PDF 混淆。

~~~sh
cargo run --locked -p argus-application --example documents -- artifacts/documents-check
mkdir -p artifacts/word-check
soffice --headless --convert-to pdf --outdir artifacts/word-check artifacts/documents-check/Argus-2026-12.docx
python3 scripts/check_documents.py artifacts/documents-check artifacts/word-check/Argus-2026-12.pdf
cargo run --locked -p argus-application --example exchange -- artifacts/exchange-check
python3 scripts/check_exchange.py artifacts/exchange-check
~~~

独立校验器检查所有文本块、引文链接、边界、长标题、段落、脱敏标记与文件摘要。另把 PDF 和 DOCX 转换结果按页查看，核实中英文、行距、图文边距、链接及跨页可读性。不带上游压缩包的交换命令只验证 STIX 和 Aether 文件协议。操作已核对版本的实际 TraceGraph 读取器见[兼容范围](decisions/006-exchange.md)。

[性能复现步骤](performance.md)单独执行。停止编译与其他高负载进程，保留硬件信息和原始计时。冷启动、建库、迁移和万行导入各 20 次，混合检索、详情与图谱分别 100 次。未测的机器不沿用此结果。

## 本机模型的独立试验

常规回归使用可控响应，覆盖成功、拒绝、复核差异、引用错误与计费流程。另有[独立实测](inference.md)，使用公开的小型量化模型和回环推理服务。此项不需要云账号。拒收次数和缓存命中数分别记录。不要把脚本正常结束解释为每次回答均可信。

## 只读 CI

[常规检查](../.github/workflows/verify.yml)在 Linux 执行数据库与界面回归，在受信分支构建 Windows 和 macOS 版本并进行原生试装。[容量作业](../.github/workflows/capacity.yml)在测试驱动变更或手动触发时独立执行。两者仅授权读取仓库内容，检出后不保留 Git 凭据，未使用发布证书。Apple Silicon 运行器在独立临时目录准备 Rust。每次构建产物保留 14 天，长期复核使用随交付提供的归档与 SHA-256。

## 身份与交付检查

在 FLAMINGOFF 的完整检出和已核实的本机 GitHub 登录环境中运行。以下命令只读取仓库历史和 GitHub 状态。脚本不会设置身份、创建提交或推送。

~~~sh
python3 scripts/identity.py
git fetch origin main
python3 scripts/identity.py --remote
~~~

推送后在交付提交上重新 fetch，再执行 python3 scripts/identity.py --delivered。脚本核对原始身份、尾注、保护规则、默认分支 SHA、逐一远端映射及包含匿名记录的全部贡献者分页。GitHub 统计有缓存，等待刷新后再重试。仓库状态或授权有变化时停止远端写入并保留源码、完整差异和既有历史。CI 使用只读仓库权限，不回写提交或发布 Release。
