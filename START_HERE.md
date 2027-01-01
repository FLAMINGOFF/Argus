# Argus 开发交接包

这是设计与验收资料，目标是完成一个能够安装的安全情报桌面应用和配套团队服务。资料包不含可安装软件、真实密钥或真实设备清单。

## 交给 Codex

把整个 ZIP 连同以下启动指令交给 Codex。若所用入口无法直接读取压缩包，将它解压到独立目录，连同目标项目一起交给 Codex。目标仓库已有 AGENTS.md 时保留原文件，不要用解压操作覆盖它。

> 解压并阅读 Argus 交接包。按照 AGENTS.md 和 Argus-Design-zh-CN.md，连续完成 V0 预检与 V1 至 V7 的所有功能、测试、修复、双平台构建、文档和交付。中途不需要问我，直接全部完成。按授权向我的 Argus 仓库提交并推送，GitHub Contributors 只能是 FLAMINGOFF。执行身份预检和远端终验，禁止机器人提交与额外共同署名。不要在某一版或计划阶段停止。外部环节受阻时先做完其余工作，保留源码、可用产物与可复核的证据。最后用中文一次性汇报真实完成状态。

相同指令单独保存在 CODEX_START.txt。已指定工作目录时先核对仓库，未指定时按设计第 01 章选择目标。不得将资料包本身误当作已经开发完成的应用。

## 文件用途

| 文件 | 读取方式 |
| --- | --- |
| AGENTS.md | 持续执行、工作区保护与 GitHub 约束。实施过程中每次续作都应保留。 |
| Argus-Design-zh-CN.md | 25 章项目设计正文。用于提取需求和实现，按章节编号追踪。 |
| Argus-Design-zh-CN.pdf | 便于阅读的版本，附界面图和数据流图，目录可跳转。 |
| acceptance/verification.csv | 72 条基准验收案例。预期行为保留不动，实际结果另存。 |
| acceptance/results-template.csv | 验收结果表模板，初值全部 NOT_RUN。复制后使用，不得伪造通过状态。 |
| contracts/README.md | 测试契约、时间语义、样例用法与离线校验说明。 |
| contracts/*.schema.json | SC-042 输入与断言、受引文约束的 AI 摘要结构。 |
| fixtures/*.json | 虚构的事件回放与结构化摘要，不能用于实际安全研判。 |
| verify_handoff.py | 检查交接材料结构、引用、时点和编号。只验证材料，不测试产品。 |
| SHA256SUMS | 包内原始文件摘要。校验时以刚解压、尚未修改的副本为准。 |

## 一次性资料检查

在包根目录运行 python3 verify_handoff.py。Windows 可使用 py -3.11 verify_handoff.py。需要 Python 3.11 以上和 jsonschema 4.x，生产应用不依赖本检查环境。遇到缺少依赖时仍可按 Markdown 继续实施。

对照 PDF 第 8 页和第 10 页可查看两幅设计图。正文以 Markdown 为准。以实际测试记录判断产品完成情况，文件完整性校验不代表应用通过验收。
