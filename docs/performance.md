# 离线性能记录

应用提交 [4c46eb103bd738f832ffbf0a178e11f1c7408bbd](https://github.com/FLAMINGOFF/Argus/commit/4c46eb103bd738f832ffbf0a178e11f1c7408bbd)。在三套受控环境各执行 380 次计时，五项目标均达到。所有计时单位为毫秒。检索、详情、图谱和冷启动看 P95，万行导入逐批核对。目标来自[设计第 21 章](../Argus-Design-zh-CN.md)。测量覆盖 release 应用核心、真实前端和 Chromium。原生系统 WebView 的试装与重启见[交付清单](DELIVERY.md)，两组数据分开记录。

|环境|冷启动 P95|检索 P95|详情 P95|图谱 P95|最慢万行导入|原始数据|
|---|---:|---:|---:|---:|---:|---|
|设计上限|5000|500|350|2000|90000|每端 380 次|
|macOS|842.446|307.247|342.003|479.798|18815.948|[380 条明细](evidence/performance/macos.jsonl) · [环境与统计](evidence/performance/macos.json)|
|Windows|415.272|66.868|100.913|169.306|32163.880|[380 条明细](evidence/performance/windows.jsonl) · [环境与统计](evidence/performance/windows.json)|
|Linux|1028.664|82.135|103.785|259.981|7498.035|[380 条明细](evidence/performance/linux.jsonl) · [环境与统计](evidence/performance/linux.json)|

## 环境与测量边界

各平台均使用 Rust 1.94.0、锁定依赖、发布构建、Playwright 和 psutil 7.2.2。计时时关闭在线采集和模型，所有输入由合成数据生成。运行器是虚拟环境，底层磁盘介质未独立确认。macOS 虚拟机内存低于设计参考的 16 GB，结果只适用于下列实测环境。

- **macOS**　macOS-15.8.3-arm64-arm-64bit，Apple M1 (Virtual)，3 个逻辑 CPU，内存 7.00 GiB。Node v24.24.0，Chromium 161.0.8219.4。2027-01-01 11:07:56 至 11:16:32 UTC。
- **Windows**　Windows-2025Server-10.0.26100-SP0，AMD EPYC 9V45 96-Core Processor，4 个逻辑 CPU，内存 15.99 GiB。Node v24.24.0，Chromium 161.0.8219.4。2027-01-01 11:02:10 至 11:19:09 UTC。
- **Linux**　Debian 13，内核 6.18.64，AMD EPYC 9V74。容器每 100 ms 有 400 ms CPU 配额，内存上限 16 GiB，使用 overlay 存储。Node v24.22.3，Chromium 156.0.8078.79。2027-01-01 11:08:28 至 11:12:25 UTC。

[GitHub 计量记录](evidence/performance/ci.json)含两端的作业、时间、源提交和构建归档摘要。Linux 记录来自当前云端工作区。运行前后均核对合成库固定种子 764203、10 万条公告修订、2 万条组件记录、2 万个主事件、3000 个任务、30 万条边、10 万条搜索索引。使用完整 SQLite 文件与真实解析和计算路径。

- 每次冷启动新建 Rust 进程和浏览器，打开工作区直到首页第一项可交互，并再经过两帧渲染。没有刻意清空操作系统页缓存。建库与迁移另测。
- 每类交互均先预热。检索各 25 次中文短词、中文分组词、英文短语和精确编号。验证 IPC 的输入、结果行数及首条编号与屏幕一致。前三类首屏恰有 50 条，编号唯一命中。详情选择 100 个不同编号，核对指定事件、任务表和引用。图谱 120 个节点、240 条有向边，选中边、打开详情后才停止计时。再独立检查 240 行表格。
- 每批导入以相同数据的新副本为起点，从读取文件到入库并重算 3000 个受影响事件。重新打开后独立核对组件总数为 30000、任务总数为 6000。制作初始副本和事后校验不计入导入耗时。
- P95 为升序排列的第 ceil(0.95 × 样本量) 项。进程树内存每 50 ms 取样一次。浏览器计入控制器和子进程 RSS，共享页可能重复。建库、迁移和导入只计 Rust 进程。短操作可能错过峰值，显存未计。

## 每项观测

|环境|场景|次数|中位数 ms|P95 ms|最大 ms|进程树峰值 MiB|
|---|---|---:|---:|---:|---:|---:|
|macOS|冷启动|20|681.799|842.446|2295.418|486.8|
|macOS|混合检索|100|131.241|307.247|1231.245|609.2|
|macOS|详情|100|168.773|342.003|458.877|623.0|
|macOS|图谱|100|317.642|479.798|540.855|1043.5|
|macOS|万行导入及重算|20|17187.962|18451.598|18815.948|65.5|
|macOS|建库|20|9.560|17.017|17.633|11.2|
|macOS|空库迁移 5 到 8|20|11.865|15.948|19.928|11.2|
|Windows|冷启动|20|371.007|415.272|928.999|370.1|
|Windows|混合检索|100|50.174|66.868|67.823|484.3|
|Windows|详情|100|100.090|100.913|101.996|497.7|
|Windows|图谱|100|146.303|169.306|208.025|942.7|
|Windows|万行导入及重算|20|29738.123|31230.126|32163.880|21.6|
|Windows|建库|20|49.725|54.285|58.444|7.8|
|Windows|空库迁移 5 到 8|20|58.011|65.360|67.322|8.2|
|Linux|冷启动|20|743.125|1028.664|1045.431|750.4|
|Linux|混合检索|100|59.333|82.135|100.849|864.7|
|Linux|详情|100|100.122|103.785|165.256|880.6|
|Linux|图谱|100|207.803|259.981|528.715|1309.2|
|Linux|万行导入及重算|20|6131.680|6949.559|7498.035|33.3|
|Linux|建库|20|9.096|13.858|14.228|9.1|
|Linux|空库迁移 5 到 8|20|8.502|15.974|27.337|9.1|

### 导入分项

各列 P95 独立排序。排除重算的流程已包含预览时间。每批总耗时包含重算，用这个更长的耗时与限值比较。

|环境|预览 P95|排除重算 P95|风险重算 P95|
|---|---:|---:|---:|
|macOS|215.958|9096.995|9571.000|
|Windows|88.635|27738.820|4312.721|
|Linux|109.184|3188.710|4089.709|

### 详情时间分布

主计时从调用 Playwright 点击开始，包含定位、滚动、可交互性检查、正常点击、请求、核对当前编号和任务及引用、再等两帧并把结果传回控制器。较大的控制器延迟仍计入门槛。下表为同一批 100 条详情记录的独立 P95。分项区间有交叉，各列不能直接相加。

|环境|调用点击至返回|按下到发起请求|IPC 往返|收到响应到两帧后|按下到两帧后|完整计时|
|---|---:|---:|---:|---:|---:|---:|
|macOS|157.128|3.300|30.500|242.900|257.900|342.003|
|Windows|38.422|1.200|3.500|62.000|65.700|100.913|
|Linux|53.899|3.600|11.000|57.800|63.700|103.785|

「按下」取浏览器可信的 pointerdown 事件。「收到响应到两帧后」含 React 更新、浏览器调度与控制器的内容检查，无法单凭这一列推断纯绘制时间。回调仍会等待目标行对应的 IPC 成功。原始记录可逐次检查这些分段。


## 发现、修正与早期记录

第一次 Apple Silicon 作业在同步运行器预装的 Rust 组件时冲突，未生成计时。后续作业使用独立临时工具链。第二次作业中混合检索 P95 为 531.435 ms，超出 500 ms。其中搜索“维护”的 25 次 P95 为 636.062 ms。新构建相同短词为 317.898 ms。

FTS5 三元组索引不能直接定位一两个字符。当前无其他筛选的短词检索先按页面顺序检查四倍页长。命中不足以确定下一页时，在同一条语句内继续检查完整修订集合。历史查询和复合条件仍查全部相符修订。对照覆盖多版本、罕见词、零命中、混合大小写、重复时间及两个翻页方向。最新详情与时间线复用一次实际读取，历史仍单独计算。见[分页对照](../crates/application/tests/storage.rs)和[界面断言](../apps/desktop/tests/quickstart.mjs)。

第三次 macOS 作业检索 P95 回落到 304.454 ms，详情 P95 为 351.730 ms，超过 350 ms。前端按语言与时区复用格式器，展开时间线时一次性分组转载。保留原来的完整计时，另加点击与渲染分段。第四次的详情 P95 为 348.054 ms，接近上限。虚拟机波动可明显影响结果。

另在同一 Linux 合成库上比较[优化前](evidence/performance/detail-before.jsonl)与[优化后](evidence/performance/detail-after.jsonl)。各记录 320 次浏览器操作，逐项核对输入、结果数和序号一致。按下至发起请求的中位数从 2.2 降至 1.8 ms。完整详情中位数分别为 100.168 和 100.136 ms，P95 为 100.893 和 116.558 ms。这一对照只表明请求前的处理变短，未显示整体 P95 改善。没有额外记录建库、导入或内存，因此单独保留为诊断数据。

下表保留此前所有完整轮次。Linux 第七轮使用同一种子预建的库，其余从空目录生成。第四轮 Linux 的导入与部署归档校验有短暂重叠。托管计量记录保留了[第一轮](evidence/performance/ci-first-attempt.json)、[第二轮](evidence/performance/ci-second-attempt.json)、[第三轮](evidence/performance/ci-third-attempt.json)和[第四轮](evidence/performance/ci-fourth-attempt.json)。同一作业内单个平台失败时，另一端结果独立记录。

|环境|冷启动 P95|检索 P95|详情 P95|图谱 P95|最慢万行导入|原始数据|
|---|---:|---:|---:|---:|---:|---|
|Linux 1 · d4100f2|906.553|216.532|105.363|317.286|6362.945|[380 条明细](evidence/performance/initial.jsonl) · [环境与统计](evidence/performance/initial.json)|
|Linux 2 · a3fd0bc|896.817|207.595|102.243|289.430|6572.922|[380 条明细](evidence/performance/current.jsonl) · [环境与统计](evidence/performance/current.json)|
|Linux 3 · 369be8d|935.325|216.483|104.826|336.858|8170.705|[380 条明细](evidence/performance/third.jsonl) · [环境与统计](evidence/performance/third.json)|
|Linux 4 · 91a5ad2|918.478|211.010|100.675|242.534|11259.394|[380 条明细](evidence/performance/final.jsonl) · [环境与统计](evidence/performance/final.json)|
|Linux 5 · 6b25a0e|875.258|216.521|112.144|297.553|6981.354|[380 条明细](evidence/performance/fifth.jsonl) · [环境与统计](evidence/performance/fifth.json)|
|Linux 6 · 76c1c37|810.186|223.573|102.486|268.397|7305.468|[380 条明细](evidence/performance/sixth.jsonl) · [环境与统计](evidence/performance/sixth.json)|
|Linux 7 · a962cac|867.718|99.997|125.688|268.680|7236.445|[380 条明细](evidence/performance/seventh.jsonl) · [环境与统计](evidence/performance/seventh.json)|
|Linux 8 · 753bb67|1066.980|84.277|142.795|350.404|6856.536|[380 条明细](evidence/performance/eighth.jsonl) · [环境与统计](evidence/performance/eighth.json)|
|Windows 1 · f25cee5|544.613|283.755|100.883|228.485|52720.433|[380 条明细](evidence/performance/windows-before-1.jsonl) · [环境与统计](evidence/performance/windows-before-1.json)|
|macOS 2 · 76c1c37|887.453|531.435|338.835|519.851|14697.329|[380 条明细](evidence/performance/macos-before.jsonl) · [环境与统计](evidence/performance/macos-before.json)|
|Windows 2 · 76c1c37|555.751|283.510|101.128|227.126|70976.910|[380 条明细](evidence/performance/windows-before-2.jsonl) · [环境与统计](evidence/performance/windows-before-2.json)|
|macOS 3 · 753bb67|1233.190|304.454|351.730|512.553|12796.908|[380 条明细](evidence/performance/macos-attempt-3.jsonl) · [环境与统计](evidence/performance/macos-attempt-3.json)|
|Windows 3 · 753bb67|514.204|83.592|101.162|230.590|59553.623|[380 条明细](evidence/performance/windows-before-3.jsonl) · [环境与统计](evidence/performance/windows-before-3.json)|
|macOS 4 · c45c125|968.541|263.235|348.054|476.159|15999.909|[380 条明细](evidence/performance/macos-attempt-4.jsonl) · [环境与统计](evidence/performance/macos-attempt-4.json)|
|Windows 4 · c45c125|665.631|83.540|101.113|240.496|39515.510|[380 条明细](evidence/performance/windows-before-4.jsonl) · [环境与统计](evidence/performance/windows-before-4.json)|

## 复算与重新测量

Python 3.11+ 即可离线复算。下列命令检查规模、场景、全部耗时和统计结果。缺少样本、任一导入批次超过上限或 P95 超标时退出码非零。复算 macos-before.json 和 macos-attempt-3.json 将分别重现检索或详情超标的退出状态。

~~~sh
python3 -S scripts/performance.py docs/evidence/performance/macos.json --verify
python3 -S scripts/performance.py docs/evidence/performance/windows.json --verify
python3 -S scripts/performance.py docs/evidence/performance/linux.json --verify
~~~

重跑需要 psutil 7.2.2 和 Chromium，按需设置 CHROME_BIN。使用尚不存在的输出目录，临时空间至少预留 2 GiB。禁止将真实工作区作为测试库。

~~~sh
(cd apps/desktop && npm ci && npm run build && npx --no-install playwright install chromium --only-shell)
cargo build --release --locked -p argus-application --example benchmark
python3 scripts/performance.py artifacts/performance-new
python3 -S scripts/performance.py artifacts/performance-new --verify
~~~

[样本生成](../crates/application/examples/benchmark.rs) · [浏览器计时和断言](../apps/desktop/tests/performance.mjs) · [统计与复算](../scripts/performance.py) · [反向测试](../tests/test_performance.py)
