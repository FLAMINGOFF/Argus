# SC-042 验收样例

全部记录均为虚构，网址以 `.invalid` 结尾。按离线输入处理，禁止请求样例网址。两个 Schema 都使用 JSON Schema Draft 2020-12，引用只指向本文件。测试样例给出预期结果，不代表 Argus 已完成开发或通过验收。

## 回放契约

读取 `fixtures/sc-042.json`。仅将 `events` 作为主线输入，每条记录按 `evidence_id` 去重。产品与公告编号取顶层 `product` 和 `advisory_id`。将 `checkpoints` 交给断言程序，禁止模型、规则或页面直接读取预期值。

- `published_at` 记录来源标注的发布时间，`observed_at` 记录 Argus 首次获知时间。以墨尔本时区显示，按实际时刻比较。纳入 `observed_at <= as_of`，同一时刻按数组顺序处理后统一计算。同一 URL 的两次修订须分开保存。周二 08:27 尚未观测修订，回放仍按首版判断。
- `event_count` 是归并后的情报事件数，`official_revisions` 是厂商版本数，`reprint_count` 是转载数。三篇转载的 `cites` 都指向首版，`independent_origins` 始终为 1。转载不得覆盖厂商后续修订。
- `advisory_ref` 和 `inventory_ref` 指向该时点实际采用的两条证据。每个平台以 `installed` 和 `fixed` 记录已装及公告修复版本。本例只测同一维护分支的两个版本，不能据此推断所有生态的版本区间规则。
- `state` 是本例的界面验收投影。产品可用单独的适用性判断和任务状态，但须能投影到下表。`new_upgrade_alerts` 仅统计相邻时点间新增的升级提醒，回放应只读。重复导入同一批证据不得再次通知。

| 检查点 | 墨尔本时间 | macOS 预期 | 关键断言 |
|---|---|---|---|
| C1 | 周一 09:00 | `unaffected` | 按当时证据满足要求 |
| C2 | 周一 11:20 | `unaffected` | 三篇转载归入原事件，无新增升级提醒 |
| C3 | 周二 08:30 | `reopened` | 修订改变原结论，仅向 macOS 新增一次升级提醒 |
| C4 | 周二 14:40 | `verified` | 新清单证实升级，保留此前判断 |
| M1 | 周二 08:31 | `needs_review` | 从 C3 独立分叉，版本为空，既有任务保持未结 |

Windows 在全部检查点均为 `unaffected`。验证 M1 时，复制截至 C3 的输入前缀，仅追加 `missing_version_case.event` 并对照该分支的 `checkpoint`。保留 C3 的历史证据，既不把空值当作 0，也不把旧版本冒充最新观测。M1 不写回主线。

## AI 摘要契约

`fixtures/ai-brief.json` 是 C3 时点的预期输出示例。仅提供公开厂商公告 `adv-v1`、`adv-v2` 及请求元数据，设备清单、检查点和预期输出均留在本地。对接结构化输出时，可去掉顶层 `$schema` 元数据，再将其余对象用作输出结构。每个对象字段必填并拒绝多余字段。实际模型兼容性由集成测试验证。

1. 核对 `advisory_id`、`as_of`、`locale` 与请求一致。空结果、拒答、截断及不合法输出按不可用处理，回退到本地证据视图。
2. 本地二次检查 `claims` 非空，每项必须有非空正文和不重复的证据引用。引用必须属于本次允许且截至请求时刻已知的公开材料。`change` 至少同时引用修订前后的原文，`fact` 为可核对事实，`uncertainty` 说明证据边界。
3. 把事实中的产品、平台和版本与来源对照。引用存在不等于论断成立。拒绝伪造 ID、引用后续证据、夹带私人清单、无依据推断入侵或新增自动执行指令。模型无权改变任务状态。测试断言语义和引用，不要求逐字复现。

## 离线校验

在交接包根目录运行。依赖 Python 3.11 或以上及支持 Draft 2020-12 的 `jsonschema`。命令只检查结构和本例的公开引用范围，实际行为需另跑应用集成测试。

```bash
python3 - <<'PY'
import json
from pathlib import Path
from jsonschema import Draft202012Validator as Validator

def read(name):
    return json.loads(Path(name).read_text(encoding="utf-8"))

for name in ("sc-042", "ai-brief"):
    schema = read(f"contracts/{name}.schema.json")
    Validator.check_schema(schema)
    Validator(schema).validate(read(f"fixtures/{name}.json"))

brief = read("fixtures/ai-brief.json")
case = read("fixtures/sc-042.json")
assert brief["as_of"] == case["checkpoints"][2]["as_of"]
assert brief["advisory_id"] == case["advisory_id"]
assert brief["claims"]
for claim in brief["claims"]:
    refs = claim["evidence_refs"]
    assert claim["text"].strip() and refs and len(set(refs)) == len(refs)
    assert set(refs) <= {"adv-v1", "adv-v2"}
    if claim["kind"] == "change":
        assert set(refs) == {"adv-v1", "adv-v2"}
print("Schemas, fixtures and public references OK")
PY
```
