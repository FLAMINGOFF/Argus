# 资料交换与验证范围

Argus 只处理本机文件。应用层从原生文件选择器取得路径，前端只提交工作区内的证据编号。目录授权跟随当前进程。退出或撤销后需重新选择。副本的传播和历史备份不由撤权操作收回。

## TraceGraph 7.0.0

依据 [操作文档](https://github.com/FLAMINGOFF/TraceGraph/blob/f725e109be8c495e07106d6be4bcc11f2e386a4c/docs/V5OPS.md) 和 [读取器](https://github.com/FLAMINGOFF/TraceGraph/blob/f725e109be8c495e07106d6be4bcc11f2e386a4c/tracegraph/operations.py)，窗口上限为 512 KiB 与 2,048 项。单值文件名与 64 位十六进制 SHA-256 以 STIX 2.1 Indicator 输出，名称保留外部编号，来源地址与 Argus 原始引用写入 external_references。TraceGraph 的归一化行只保留名称、类型、值、时间、置信度等字段。复核来源时由名称回查同一份 Bundle 和清单，不能只保留目标软件的转写结果。

1. 以厂商 JSON 导入 examples/exchange.json，仅对已核实的公开记录允许再分发。摘要测试输入是 UTF-8 的 “Argus offline fixture.” 加一个 LF。域名 example.org 仅用作虚构引用，无需访问。
2. 在文件交接页选择 6 项，核对 2 个可导出的单值和 4 个跳过原因。选定空父目录，生成新的子目录、indicators.json、manifest.json 和 summary.txt。所有项均跳过时只生成后两者。只读预览、一次提交及重放可由 cargo test -p argus-application --test exchange 复验。
3. 用 cargo run -p argus-application --example exchange -- artifacts/exchange-samples 在新目录生成样本。用 python scripts/check_exchange.py artifacts/exchange-samples 校验 STIX 标准、模式语法、来源回查及旁车摘要。
4. 传入上述提交的 GitHub 原始 zipball 作为脚本第二项，使用只读 zipimport 加载未修改的 TraceGraph 导入模块。另以同一个 zip 内的项目根目录作为 PYTHONPATH 执行 python -B -m tracegraph.exchange stix indicators.json converted.json，转换结果读回 CEDAR-012、CEDAR-013。实际调用模块和命令行，未运行目标桌面 UI、未改动其仓库或真实案件数据库。结果保存在 docs/evidence/exchange.txt。

## Aether

[Aether 的文档](https://github.com/FLAMINGOFF/Aether/blob/1f7843ce66b4f7acf15f2e373c169dbec1ec38b7/README.md)描述了原位读取 PDF 文件夹的方式。Argus 输出带页码和证据范围的独立 PDF，索引由 Argus 自用。以内容摘要去重，目标目录内任何陌生同名文件均避开。旁车文件先落地，核验通过后才写 PDF。缺失 PDF 可以由相同证据重新补齐。源文、私有笔记和用户原件不变。测试覆盖文件夹协议和独立 PDF 阅读，尚未在 macOS 的 Aether 中实测。

## 简报与字体

三个输出使用同一项公开投影和相同编号。旧简报的正文不可变，发布仍受当下授权与撤回状态约束。PDF 内嵌子集，正文可复制。源字体为 google/fonts 的 Noto Sans SC，来自 ofl/notosanssc 目录的 Git blob fb0637bafbcd804fe32152370a1225990745b4bc。脚本 scripts/build_font.py 固定到 400 字重并另命名为 Argus Sans SC，保留原版权，许可证见 licenses/NotoSansSC-OFL.txt。输入和输出文件均有摘要，校验脚本可重新生成。脚本不随应用运行。

DOCX 使用普通可编辑的 Word 段落及页码字段。Markdown 对原文中的标记字符转义。运行 scripts/check_documents.py 时传入由 documents 示例生成的文件夹和可选的 LibreOffice 转换 PDF。回退前先保存已导出的文件，从 SQLite 迁移前的兼容备份恢复，早期应用不要打开新版数据库。
