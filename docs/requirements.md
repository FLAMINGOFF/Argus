# 设计章节与验收入口

逐项 ID、实测命令、结果和证据由 [运行记录](../acceptance/results.csv) 维护。原始条件、动作和预期保留在 [验收矩阵](../acceptance/verification.csv)。下表列出各阶段负责的章节和实现入口。

|阶段与编号|设计章节|实现与测试入口|
|---|---|---|
|V0-01 至 09|01、02、23、24|scripts/identity.py、tests/test_identity.py、.github/workflows、PROGRESS.md|
|V1-01 至 09|03、05 至 09、19|apps/desktop、crates/application、migrations/sqlite、采集与存储集成测试|
|V2-01 至 09|07、13、14、16|模型适配器、账本、报告日历及离线契约|
|V3-01 至 09|04、10 至 12|crates/domain、清单解析、任务和通知、SC-042 回放|
|V4-01 至 09|08、09、15|版本差异、关系边、时点过滤及投影重建|
|V5-01 至 09|08、12、13、15|来源谱系、冲突、复核历史和策略版本|
|V6-01 至 09|16、17、19|研究卡、定时报告、三格式导出与交换|
|V7-01 至 09|18 至 25|apps/server、migrations/postgres、部署、迁移、构建与终验|

跨阶段另测第 19 章异常输入和数据隔离、第 20 章 API、第 21 章容量与失败恢复、第 22 章原生构建。第 25 章的外部兼容性与验证时间独立记录。

## 跨阶段验证

|关注点|复查入口|
|---|---|
|业务数据、乱序、去重、双时间、缺版本分支|[独立 IPC 断言](../tests/replay_contract.py) · [逐点结果](evidence/replay.jsonl) · [领域测试](../crates/domain/tests/replay.rs)|
|无网络、无模型或密钥、重启与升级|[断网原生记录](evidence/native-linux-container.json) · [恢复断言](../crates/application/tests/recovery.rs) · [数据处理](data.md)|
|解析异常、取消、租约过期与强制退出|[来源测试](../crates/application/tests/feeds.rs) · [导入取消](../crates/application/tests/import_job.rs) · [全量日志](evidence/regression.txt)|
|模型字段授权、撤销、成本与故障|[模型契约](../crates/application/tests/models.rs) · [回环界面测试](../apps/desktop/tests/models.mjs) · [本机实测](inference.md) · [账本](../crates/application/src/budget.rs)|
|团队租户、并发、审计、恢复|[OpenAPI](../contracts/team-v1.openapi.yaml) · [服务与界面](evidence/team-contracts.txt) · [证书及数据库](evidence/container.txt)|
|实测范围和非功能要求|[容量和延时](performance.md) · [来源实测](source-checks.md) · [安装与构建](build.md) · [交付清单](DELIVERY.md)|

每条基准以两个 CSV 的相同 id 对照预期和实际，路径以仓库根目录为基准，多份证据用竖线分隔。测试准备及复跑顺序见[验证手册](testing.md)。运行记录以各批次结束的 UTC 时间为核对时间，原始时点保存在相应日志中。
