# 来源与受控联调

新建个人工作区默认离线。所有自动采集项需要逐项启用，允许保存、用于分析、再分发是分别控制的许可。个人资产清单不会作为搜索条件发送给外部源。配置中的大小是估计。单次接收最多 32 MiB，超限拒收。

|提供方|获取方式|范围与许可注意事项|
|---|---|---|
|[CISA KEV](https://github.com/cisagov/kev-data)|官方仓库 JSON|公开在野利用目录。保留 CISA 署名，列表不表示本机已受影响。|
|[FIRST EPSS](https://www.first.org/epss/api)|API 分页、离线 CSV 或 JSON|保留 FIRST EPSS、评分日期与归属。概率和百分位分别列示。|
|[GitHub Advisory Database](https://github.com/advisories)|公开 reviewed API 分页|保留来源和版本，遵守 CC BY 4.0。|
|[澳大利亚 ASD](https://www.cyber.gov.au/alerts-and-advisories)|官网入口、获许可的手工导入|逐页查看授权，无自动网页采集。|
|[CVE Program](https://www.cve.org/)|按 CVE 编号读取记录|遵守 CVE 使用条款。|
|[NVD](https://nvd.nist.gov/developers/vulnerabilities)|API 分页|This product uses data from the NVD API but is not endorsed or certified by the NVD.|
|[OSV](https://osv.dev/)|按公开公告编号读取，授权生态包可离线导入|来源数据库分别授权。未覆盖的版本需人工核实。|
|[arXiv](https://info.arxiv.org/help/api/index.html)|cs.CR Atom 元数据、标识或授权 PDF|元数据与论文原件许可分别判断。|
|RSS、Atom 和厂商资料|配置 HTTPS 公共订阅地址或导入已获许可文档|逐项保留来源和许可。不要填入私有令牌、内网地址或带认证的 URL。|

来源目录还提供 UK NCSC、ENISA、JPCERT/CC、BSI、Microsoft、Apple、Ubuntu、AWS、Google Cloud、Kubernetes、Project Zero 与 USENIX 的官方链接。目录项不计入直连数量。断流时查看最后成功时间、隔离条目和错误码，不据此认定安全或撤回。

## 可复核命令

以下命令在仓库根目录运行。第一条仅使用合成数据。其后两条需要联网，独立于个人工作区，每个指定源请求一页。接收数据只进入内存 SQLite。可把参数缩减至任意一项。不传明确的联网开关时拒绝运行。不要将定时轮询配置在这两个检查工具上。

```sh
cargo test -p argus-application --locked --test feeds
cargo run -p argus-application --locked --example check_online -- --public kev epss ghsa cve nvd osv arxiv rss atom
cargo run -p argus-application --locked --example check_online -- --public-via-curl kev epss ghsa cve nvd osv arxiv rss atom
```

直连使用应用自身的受限 HTTPS 传输层，拒绝受限地址与重定向。第二个联网命令仅在固定的公开网址范围内调用 curl，使用环境提供的出口与证书信任。不验证生产传输层的 DNS 固定、条件请求、连续翻页或后台调度。两个检查都要求真实 HTTP 成功、至少一条写入且保存来源健康记录。任意源未通过会返回非零退出状态，其他源继续测试。日志只含计数、错误类别、时间、大小和 SHA-256。

## 2027-01-01 的观察

- [受限直连](evidence/https-restricted.jsonl)中九个入口均未获得响应，程序保留重试状态。该受控 Linux 环境要求经管理的 HTTP 出口。
- [环境出口响应](evidence/https-responses.jsonl)中 CISA KEV 1883 条、GitHub 100 条、Rust 项目发行版 Atom 10 条入库，均无隔离记录。EPSS、CVE、NVD、OSV、arXiv、CISA RSS 的域名不在该环境的放行范围，重试仍无响应。离线契约保留，不据此声称这些接口当前可用。
- [早期响应解析](evidence/feed-online.jsonl)为另一轮将公开响应经标准输入交给 check_feed 的记录。和前两组分开看，不合并计数。

### 本机受限网络复测

2027-01-01 09:00 UTC，使用 91a5ad23a4dbcd2779a5a53a4df2157fce44d6fa 重建检查程序。再次执行上述两个命令，并在受审查的执行环境中重试。结果未变。[应用直连](evidence/https-final-direct.jsonl)为 0/9，全部保持可重试状态。[固定公开地址经环境出口](evidence/https-final-curl.jsonl)为 3/9，KEV 1883、GHSA 100 和 Atom 10 条成功处理。两个命令均对未成功的入口返回非零总状态。在能访问相应公开服务的受信环境中，运行同一直接检查命令复核。费用、账户数据政策及组织额度无法通过这些公共信息源检查得到，需按实际供应商项目单独核实。

### 只读 CI 复查

在 Ubuntu 24.04 的不同干净运行器上，使用应用的 HTTPS 实现执行上文第一条联网命令。每次只请求九个固定公开入口各一页。按来源分开接收和入库，不带个人清单、凭据或模型信息。表中数字是这次检查写入内存库的新增条数。HTTP 错误单独标记。在线采集独立于界面测试和安装验证，工作流总体状态不代表各来源状态。

|开始时间 UTC|提交|KEV|EPSS|GHSA|CVE|NVD|OSV|arXiv|RSS|Atom|成功入口|
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|[09:12:31](evidence/ci-live-1.jsonl)|[36a3162](https://github.com/FLAMINGOFF/Argus/actions/runs/53117133182)|1883|1000|100|1|100|1|50|29|10|9/9|
|[09:23:25](evidence/ci-live-2.jsonl)|[6b25a0e](https://github.com/FLAMINGOFF/Argus/actions/runs/53118064842)|1883|1000|100|1|100|1|50|29|10|9/9|
|[09:35:52](evidence/ci-live-3.jsonl)|[f25cee5](https://github.com/FLAMINGOFF/Argus/actions/runs/53119491219)|1883|1000|100|1|100|1|50|29|10|9/9|
|[09:38:40](evidence/ci-live-4.jsonl)|[76c1c37](https://github.com/FLAMINGOFF/Argus/actions/runs/53119770572)|1883|1000|100|1|100|1|50|29|10|9/9|
|[09:50:37](evidence/ci-live-5.jsonl)|[090a107](https://github.com/FLAMINGOFF/Argus/actions/runs/53121097732)|1883|1000|HTTP 403|1|100|1|50|29|10|8/9|
|[10:12:11](evidence/ci-live-6.jsonl)|[753bb67](https://github.com/FLAMINGOFF/Argus/actions/runs/53123212364)|1883|1000|forbidden_address|1|100|1|50|29|10|8/9|
|[10:33:30](evidence/ci-live-7.jsonl)|[c45c125](https://github.com/FLAMINGOFF/Argus/actions/runs/53125552550)|1883|1000|HTTP 403|1|100|1|50|29|10|8/9|
|[11:04:13](evidence/ci-live-8.jsonl)|[4c46eb1](https://github.com/FLAMINGOFF/Argus/actions/runs/53128776656)|1883|1000|100|1|100|1|50|29|10|9/9|

八轮合计请求 72 个公开页面，其中 69 次有真实写入。此统计按来源和轮次计数，与项目的 72 个基准用例单独记录。第五轮 GitHub 公告接口返回 403，保留失败和来源状态。第六轮该入口在地址校验时被拒绝（forbidden_address），没有取得 HTTP 响应。应用在解析结果为空或包含不允许地址时会阻止访问，记录不含具体地址，不能进一步确定原因。第七轮仍有一次 403。两次 403 都发生在引入配额头诊断之前，没有留存这些头，不能断言具体原因。第八轮 4c46eb1 的九个入口均有实际写入，其中 GitHub 公告返回 HTTP 200，新增 100 项且提示还有后续页面。

- 从第八轮起，GitHub 返回 403 时，应用只在剩余配额为零或 Retry-After 值可解析时识别为限流。优先参考服务端日期计算等待，取明确等待与重置时间中更长者。普通 403 仍表示访问被拒。等待时间过大时给出错误，旧值不参与后续调度。原始日志增加 retry_after_seconds 字段。相关情况用[传输和调度测试](../crates/application/src/sources.rs)覆盖。
- 对 GitHub 公告另做两次本机 curl 单页检查。[10:21 UTC](evidence/ghsa-repeat.jsonl) 与 [11:03 UTC](evidence/ghsa-eighth.jsonl) 均收到 200，写入 100 条。两次响应摘要相同，与本轮 CI 原始响应摘要不同。代理可能缓存，检查不用于代替生产路径或证明时效。
- 八轮 CISA RSS 均接收 29 项并隔离 1 项。第三轮起输出隔离行号和错误码，第 21 项超过单项限制，其他条目照常处理。
- EPSS、GitHub 与 NVD 单次仅取第一页，响应中的后续页标志保存在日志中。没有用第一页代指数据库全量。CVE 与 OSV 分别使用内置公开记录 ID。分页、条件请求、限流、撤回和重复接收另以[可重复夹具](../crates/application/tests/feeds.rs)验证。
- 未请求 ASD 自动抓取、个人账户、商业模型或付费接口。目录链接和手工输入另按授权处理。仅保留 HTTP 状态、时间、字节数、来源摘要、计数及诊断码，原始响应与实际工作区不进入仓库。
