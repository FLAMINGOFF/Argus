# 版本、分支和发行版

2027-01-01 · V3、V5

公告和清单共用领域规则。npm、Cargo、Go 及明确的通用数字版走 semver。PyPI 名称按点、连字符和下划线等价处理，比较采用 pep440_rs。版本比较器及锁定版本随每次判断显示。缺少条件或不认识的版本交由人工处理。名称近似不会产生版本命中。

在 OSV 的 Debian 发布线与清单明确一致时，使用 debversion 比较 epoch、上游版本和包修订。支持 Debian:12、debian-12 这样的发行版号，buster、bullseye、bookworm、trixie 分别映射到 10 至 13。pkg:deb/debian 的名称空间不会丢失，原始 purl 仍可查。只给出了 deb 而缺少发布线时需要核实。不同的发布线不匹配。没有明确发行版适用依据时不从上游版本推定回补，RPM 等其他发行版暂未接入专用比较器。

GitHub 明确的等号生成两端闭合的单点区间。first_patched_version 仅作为这条区间的修复建议。OSV 一个来源的多个适用区间取并集，合并判断优先处理明确命中和未知条件。多条都排除时显示实际达到的最高修复节点，不把尚未进入的下一维护分支列为升级目标。明确的 branch 与 same_branch 条件先于版本匹配。同名异生态组件分开评估。跨来源的矛盾独立保留，不能由最高值替代人工裁决。

运行 cargo test --locked -p argus-domain 和 cargo test --locked -p argus-application --test inventory --test review。两条维护分支正反顺序、一条精确等号和 Debian 回补、另一发行线、未知发行版均有用例。回退使用相容的升级前快照并暂停新格式输入，禁止直接让旧应用改写高版本库。
