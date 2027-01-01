use argus_application::*;
use std::path::PathBuf;
fn main() -> Result<()> {
    let out = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or_else(|| err("missing_output"))?,
    );
    std::fs::create_dir_all(&out)?;
    let dir = tempfile::tempdir()?;
    let mut s = Store::open(&dir.path().join("app.db"))?;
    let at = demo_clock()?;
    let input = ImportOptions {
        format: "vendor".into(),
        allow_exchange: true,
        ..Default::default()
    };
    let rows = decode_import(
        &input,
        include_bytes!("../../../examples/exchange.json"),
        at,
    )?;
    let ids: Vec<_> = rows
        .batch
        .articles
        .iter()
        .map(|a| a.evidence_id.clone())
        .collect();
    s.ingest("records", "vendor", &rows.batch, at)?;
    let plan = s.trace_preview(&ids, at)?;
    let done = s.export_trace("trace", &ids, &plan.fingerprint, &out.canonicalize()?, at)?;
    println!("{}", serde_json::to_string(&done)?);
    let papers = out.join("Aether");
    std::fs::create_dir_all(&papers)?;
    let folders = ArchiveFolders::default();
    folders.allow(&s.id()?, &papers.canonicalize()?)?;
    let params = ImportOptions {
        format: "paper_pdf".into(),
        allow_exchange: true,
        paper: PaperMeta {
            title: "Time Windows for Cloud Change Reviews".into(),
            authors: vec!["Argus Example Studio".into()],
            retain_text: true,
            version: "v2".into(),
            url: "https://example.org/argus/cedar-study".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let preview = Previews::default();
    let p = preview.preview_with(
        &s,
        &params,
        Some(PathBuf::from("examples/two-column.pdf").canonicalize()?),
        at,
        extract_pdf,
    )?;
    preview.commit(&mut s, "study", &p.id, &p.hash, at)?;
    let id = &s.studies("", false, 0)?[0].reference;
    let plan = s.archive_preview(id)?;
    for key in ["first", "same"] {
        let saved = s.archive_paper(key, id, &plan.fingerprint, at, &folders)?;
        println!("{}", serde_json::to_string(&saved)?);
    }
    Ok(())
}
