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
