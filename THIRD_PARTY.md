# 第三方软件和授权资料

本清单说明 Argus 7.0.0 使用的第三方内容，保留各项目的权利、版权声明和许可条款。原仓库没有为 Argus 本身指定开源许可证，本次交付不代所有者变更授权。

- [依赖清单](licenses/dependencies.tsv) 按名称、版本、声明的许可表达式、包地址和锁文件校验值列出整个工作区的依赖。Cargo 涵盖桌面、服务端、编译和测试依赖及所有目标平台。npm 区分运行模块与工具包。清单中列入一个包不代表单个安装程序携带该包。
- [声明文本](licenses/THIRD-PARTY-NOTICES.txt) 中的编号与清单末列对应。相同文本合并，保留各自来源。版本库中的 licenses/supplements.json 补充部分注册表缺少的声明，含来源版本链接与每份文字的 SHA-256。另使用同源工作区的声明、SPDX 的 Apache-2.0、MIT、MPL-2.0 通用文本和源码注释。objc2、block2、objc2-encode 及 objc2-foundation 的原始说明见相应 LICENSE.md。随附上游许可选项不代表同时选用了所有可选许可。存在 Apache-2.0 与 GPL 或 LGPL 选择时采用 Apache-2.0。
- Rust 依赖保持原包内容。MPL-2.0 涉及的源文件可按清单的 crates.io 版本链接取得，也可在 cargo fetch --locked 后从 Cargo 注册表源码缓存查阅。SQLite 通过 libsqlite3-sys 以 [SQLite 公有领域声明](https://sqlite.org/copyright.html) 的源代码构建。
- PDF 内置字体来自 [Noto Sans SC](https://github.com/google/fonts/tree/main/ofl/notosanssc)，按 [SIL Open Font License 1.1](licenses/NotoSansSC-OFL.txt) 分发。scripts/build_font.py 固定源文件摘要，导出常规字重并命名为 Argus Sans SC，PDF 按需嵌入子集。桌面图标源文件在 apps/desktop/app-icon.svg，界面图标来自 lucide-react，含 Lucide 与 Feather 的许可。
- 界面正文使用系统字体。版本号、公告编号和摘要使用 [Commit Mono](https://fontsource.org/fonts/commit-mono)，作者 Eigil Nikolajsen。取自 @fontsource/commit-mono 的拉丁字符常规与中等两个字重，按 SIL Open Font License 1.1 随安装包分发，许可全文见[声明文本](licenses/THIRD-PARTY-NOTICES.txt)。
- Windows 的 [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) 运行时及加载器按 Microsoft 的条款使用，Rust 封装的许可不取代厂商许可。安装框架为 [NSIS](https://nsis.sourceforge.io/License)。macOS 使用随系统提供的 WebKit、Keychain 和系统框架。
- 团队容器基于 Debian slim，保留系统包的 /usr/share/doc 说明。PostgreSQL、Caddy、Rust 工具链和构建用镜像使用各自的上游镜像、版本和许可。供应商数据的访问、保存、分析和再分发是独立授权，详见源码中的 docs/source-checks.md。

## 复核

使用 Python 3.11 及以上、锁定的 Rust 和 Node 环境。在 apps/desktop 运行 npm ci 后，在根目录运行以下命令。更新依赖时，先核实新增或变更的许可，必要时为不附带许可文件的包补充来源，运行不带 --check 的命令重新生成并审阅差异。

~~~sh
cargo fetch --locked
python3 scripts/licenses.py --check
~~~

桌面随包附本说明和 licenses 下的字体许可、依赖清单与声明文本。团队镜像存放在 /usr/share/doc/argus。完整源代码与补充记录可在 [Argus 仓库](https://github.com/FLAMINGOFF/Argus) 查阅。
