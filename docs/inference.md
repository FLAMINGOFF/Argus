# 本机模型实测

2027-01-01 10:59:09 至 11:00:18 UTC · [应用提交 4c46eb1](https://github.com/FLAMINGOFF/Argus/commit/4c46eb103bd738f832ffbf0a178e11f1c7408bbd) · 干净工作树

在桌面界面使用两组虚构资料，逐项确认发送给本机推理服务的字段。独立的未授权工作区在预览阶段被拦截，分析命令数为零。两组获准资料共触发 **8 次真实推理**，其中 7 次通过结构与证据校验，1 次因版本依据不足被隔离。通过项逐个打开首条引文，核对高亮文本后重做同一请求，7 次均命中缓存且回答摘要值一致。任务表始终未变。浏览器未向站外发起请求。

## 结果与证据

下表单位为毫秒。从点击确认到对话框关闭并取得本次结果计时，包括模型、应用与自动化开销。两批中位数分别为 7021.39 和 112.14。此处只说明本次小样本的表现，常规查询性能见[离线基准](performance.md)。

|合成公告|任务|校验结果|生成|命中缓存|
|---|---|---|---:|---:|
|LumenLab/LM-017|分类|1 条论断通过|7923.82|135.90|
|LumenLab/LM-017|翻译|1 条论断通过|7266.16|95.82|
|LumenLab/LM-017|摘要|1 条论断通过|7988.45|104.32|
|LumenLab/LM-017|问答|1 条论断通过|6421.51|109.98|
|SC-042|分类|隔离，unsupported_version|6465.44|无|
|SC-042|翻译|1 条论断通过|7000.63|112.14|
|SC-042|摘要|1 条论断通过|6466.14|116.11|
|SC-042|问答|2 条论断通过|7042.15|116.77|

- [逐次记录](evidence/inference/local.jsonl)保留用途、引用标识、预览和回答的 SHA-256、缓存、拒收原因及任务状态。摘要按 JavaScript 的 JSON.stringify 序列化再计算。
- [推理进程计时](evidence/inference/inference-times.txt)仅保留新进程的加载、生成开始、用时、截断状态和退出行。8 次生成均结束，无截断。命中缓存与未获授权的请求未增加生成次数。
- [浏览器断言](../apps/desktop/tests/local-inference.mjs)连接实际 Rust IPC。在界面点开引文并逐字核对，检查预览未出现合成资产名、清单标识或设备笔记。命令行不传用户资料、项目或凭据。
- 校验通过仅表示满足当前规则，无法保证翻译、归纳、分类或每句话的语义正确。模型不会批准修复或直接改动资产。结论需回到原文人工复核。

## 运行条件

Debian 13 x86_64，AMD EPYC 9V74，CPU 推理，3 线程，单槽位，8192 上下文。Rust 1.94.0，Chromium 156.0.8078.79，Node 24.22.3。期间另有回归测试，同一台机器上再次运行时间和输出都可能不同。

使用 [llama.cpp b13880](https://github.com/ggml-org/llama.cpp/releases/tag/b13880) 提供本机 OpenAI 兼容接口，选择 Argus 的 mlx 配置。实际推理后端为 llama.cpp。本次未运行 Apple MLX、oMLX 或 Ollama 原生服务。三类适配器另有[受控协议测试](../apps/desktop/tests/models.mjs)。未发起付费调用，未连接用户云端项目。

权重为 Qwen3-0.6B-Q4_K_M.gguf，396705472 字节，SHA-256 为 `ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a`。直接访问模型站点在本环境受限，因此从公开的 tripilot-model-qwen 0.1.0-alpha.1 配套分包中提取数据，核对每份及合并后的校验值。随项目提供[版本及上游标识](evidence/inference/runtime.json)和[分片校验](evidence/inference/weight-checks.txt)。交付包不含推理引擎或权重。

## 复验

仅在已获准使用的隔离测试环境执行。使用自行准备并核验的引擎和模型，限制回环端口访问。以下命令使用与本次一致的参数，服务无认证，测试完成后在启动终端按 Ctrl+C 关闭。命令中的引擎版本对 enable_thinking 参数会给出弃用提示。

~~~sh
llama-server --host 127.0.0.1 --port 39847 --offline --no-ui --no-agent --no-ui-mcp-proxy \
  --model Qwen3-0.6B-Q4_K_M.gguf --alias qwen3-0.6b-argus --parallel 1 --ctx-size 8192 \
  --threads 3 --threads-batch 3 --seed 764203 --chat-template-kwargs '{"enable_thinking":false}' \
  --reasoning-budget 0 --jinja
~~~

在完整 Git 工作树中按[验证手册](testing.md)准备依赖和浏览器，另开终端执行以下命令。脚本使用临时工作区，强制校验引用、显示、缓存和任务不变。收到结构化拒收也会记录。判读结果时请同时查看 summary 中的 accepted 和 rejected。

~~~sh
cd apps/desktop
npm ci
npm run build
node tests/local-inference.mjs mlx 39847 qwen3-0.6b-argus
~~~

## 调试历程

最初在 c45c125 上，[SC-042](evidence/inference/baseline-sc.jsonl) 仅问答通过，[LumenLab](evidence/inference/baseline-lumen.jsonl) 四次均被隔离。错误集中于版本归属、模型错写引用和单篇证据声称发生修订。此后把安全格式的引用号限制在本次获准集合内，细化任务指令，在原文和结构化条件同时支持时分别处理受影响起点与修复版本。对应的[反向用例](../crates/application/tests/models.rs)继续拒绝对调的版本和跨平台猜测。

开发工作树的 [SC-042](evidence/inference/development-sc.jsonl) 和 [LumenLab](evidence/inference/development-lumen.jsonl) 经本机诊断转发合计通过 7 次。[直接连接的开发轮次](evidence/inference/development-direct.jsonl)通过 6 次，另有一次问答因依据不足被拦截。三份记录的 app 字段是当时的 Git 基线，均含尚未提交的改动。表中数据只采用最上方标明的干净提交，不将早期试验合并计分。
