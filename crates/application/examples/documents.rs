//! Generate an entirely fictional monthly report for independent document QA.
use argus_application::*;
use argus_domain::Time;
use serde_json::json;
use std::path::PathBuf;

fn t(s: &str) -> Time {
    s.parse().unwrap()
}
fn main() -> Result<()> {
    let out = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or_else(|| err("missing_output"))?,
    );
    std::fs::create_dir_all(&out)?;
    let dir = tempfile::tempdir()?;
    let mut s = Store::open(&dir.path().join("report.db"))?;
    let start = t("2026-12-01T00:00:00+11:00");
    let mut items = vec![];
    for (index, (title, topic)) in [
        ("跨平台资产清单的版本识别与变更追踪", "设备检查"),
        ("云端身份审阅的时间窗口", "身份管理"),
        ("青岚同步服务的维护分支说明", "依赖清单"),
        ("归档提醒聚合与证据保留期限", "事件响应"),
        ("虚构测试环境中的访问日志索引", "日志管理"),
        ("简报修订流程中的来源更正", "来源核对"),
        ("本地记录与上游发布日期的时区差异", "时间回放"),
        ("离线安装包的清单核对", "供应链"),
        ("服务升级前的兼容性复核", "运行维护"),
    ]
    .iter()
    .enumerate()
    {
        let id = format!("EX-{:03}", index + 1);
        let title = if index == 0 {
            format!(
                "{title}——将重复观测归并为一条记录后，如何区分不同维护分支、平台、版本范围和首次可用的修复说明，并为后续复核保留逐条证据与采集时间（虚构资料）"
            )
        } else {
            format!("{topic}  /  {title}")
        };
        items.push(json!({"id":id,"title":title,"text":"仅用于格式核对。","product":"青岚","url":format!("https://example.org/argus/records/{}?view=public&lang=zh",id)}));
    }
    items.push(
        json!({"id":"LOCAL-ONLY","title":"NeverPublishMarker","text":"token=private-marker"}),
    );
    items.push(json!({"id":"EX-REPRINT","title":"不应重复统计的转载","cites":"EX-001"}));
    let opts = ImportOptions {
        format: "vendor".into(),
        allow_exchange: true,
        ..Default::default()
    };
    let batch = decode_import(&opts, json!(items).to_string().as_bytes(), start)?.batch;
    s.ingest("first", "vendor", &batch, start)?;
    s.ingest("repeat", "vendor", &batch, start)?;
    let end = t("2026-12-31T23:10:00+11:00");
    let last=decode_import(&opts,br#"{"id":"EX-009","revision":2,"title":"Reviewing maintenance updates across two platforms","url":"https://example.org/argus/records/EX-009-v2"}"#,end)?.batch;
    s.ingest("last", "vendor", &last, end)?;
    let at = t("2027-01-01T00:10:00+11:00");
    let r = s.generate("monthly", ReportKind::Monthly, at, at)?;
    assert_eq!(
        (r.body.new_events, r.body.changed, r.body.gaps.len()),
        (10, 1, 29)
    );
    let plan = s.publication(&r.id)?;
    assert_eq!((plan.included, plan.excluded), (9, 1));
    for kind in [Format::Pdf, Format::Docx, Format::Markdown] {
        let bytes = plan.render(kind)?;
        println!(
            "{} {} {}",
            kind.ext(),
            bytes.len(),
            argus_domain::hash(&bytes)
        );
        atomic_new(&out.join(format!("Argus-2026-12.{}", kind.ext())), &bytes)?;
    }
    atomic_new(
        &out.join("expected.json"),
        &serde_json::to_vec_pretty(&plan)?,
    )?;
    Ok(())
}
