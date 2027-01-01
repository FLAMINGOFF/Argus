//! Explicit, file-only exchange. Neither destination's database is opened.
//! The UI may submit evidence IDs, never absolute or relative file names.
use crate::*;
use argus_domain::{Article, Kind};
use chrono::SecondsFormat;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
const TRACE_LIMIT: usize = 512 * 1024;
const TRACE_COUNT: usize = 2048;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceRow {
    pub reference: String,
    pub reason: String,
    pub indicator: Option<Value>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TracePreview {
    pub rows: Vec<TraceRow>,
    pub fingerprint: String,
    pub bundle: Option<Value>,
    pub summary: String,
    pub included: usize,
    pub skipped: usize,
    pub bytes: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    kind: String,
    value: String,
    valid_from: Time,
    valid_until: Option<Time>,
    confidence: Option<u8>,
    verified: bool,
}
fn stamp(t: Time) -> String {
    t.to_utc().to_rfc3339_opts(SecondsFormat::Micros, true)
}
fn id(kind: &str, digest: &str) -> String {
    format!(
        "{kind}--{}",
        Uuid::new_v5(
            &Uuid::NAMESPACE_URL,
            format!("https://github.com/FLAMINGOFF/Argus/{kind}/{digest}").as_bytes()
        )
    )
}
fn indicator(a: &Article, now: Time) -> std::result::Result<Value, &'static str> {
    if !matches!(a.kind, Kind::Advisory | Kind::Independent) || a.cites.is_some() {
        return Err("unsupported_object");
    }
    let body = &a.meta["indicator"];
    if body.is_null() {
        return Err("advisory_only");
    }
    let input: Candidate =
        serde_json::from_value(body.clone()).map_err(|_| "unsupported_pattern")?;
    if !input.verified {
        return Err("unverified");
    }
    let url = a.url.as_deref().ok_or("missing_source")?;
    if a.external_id.chars().count() > 128 || a.source.chars().count() > 100 {
        return Err("identifier_length");
    }
    let key = input.value;
    if private_fragment(&key) || key.len() > 512 || key.trim() != key || key.is_empty() {
        return Err("unsafe_value");
    }
    let pattern = match input.kind.as_str() {
        "sha256" if key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()) => {
            format!("[file:hashes.'SHA-256' = '{}']", key.to_ascii_lowercase())
        }
        "filename"
            if !key.to_ascii_uppercase().starts_with("CVE-")
                && !key.to_ascii_uppercase().starts_with("GHSA-")
                && !key.starts_with('.')
                && !key.ends_with('.')
                && !key.contains("..")
                && key
                    .chars()
                    .all(|c| c.is_alphanumeric() || "_. -()+".contains(c)) =>
        {
            format!("[file:name = '{key}']")
        }
        _ => return Err("unsupported_pattern"),
    };
    if input.confidence.is_some_and(|v| v > 100) {
        return Err("invalid_confidence");
    }
    if let Some(end) = input.valid_until {
        if end <= input.valid_from {
            return Err("invalid_period");
        }
        if end <= now {
            return Err("expired");
        }
    }
    if input.valid_from > now {
        return Err("not_yet_valid");
    }
    let mut value = json!({
      "type":"indicator","spec_version":"2.1","id":id("indicator",&a.evidence_id),
      "name":format!("{} · Argus",a.external_id),
      "created":stamp(a.observed_at),"modified":stamp(a.modified_at.unwrap_or(a.observed_at).max(a.observed_at)),
      "pattern_type":"stix","pattern_version":"2.1","pattern":pattern,"valid_from":stamp(input.valid_from),
      "external_references":[{"source_name":a.source,"external_id":a.external_id,"url":url},{"source_name":"Argus","external_id":a.evidence_id}]
    });
    if let Some(end) = input.valid_until {
        value["valid_until"] = json!(stamp(end))
    }
    if let Some(c) = input.confidence {
        value["confidence"] = json!(c)
    }
    Ok(value)
}
fn trace_plan(db: &Connection, references: &[String], now: Time) -> Result<TracePreview> {
    if references.is_empty() || references.len() > TRACE_COUNT {
        return Err(err("batch_size"));
    }
    let mut seen = BTreeSet::new();
    let mut items = vec![];
    let mut rows = vec![];
    let mut summary =
        String::from("Argus  /  TraceGraph  /  STIX 2.1\n\n调查摘要  ·  Investigation summary\n");
    for (n, reference) in references.iter().enumerate() {
        let a = revision(db, reference)?;
        let result = if !seen.insert(reference) {
            Err("duplicate")
        } else if withdrawn_now(db, &a)? {
            Err("withdrawn")
        } else if !public_copy(&a, db)? {
            Err("restricted")
        } else {
            indicator(&a, now)
        };
        let (reason, indicator) = match result {
            Ok(value) => {
                summary.push_str(&format!(
                    "\n{}. {}  /  {}\n{}\n{}  –  {}\n{}\n{}\n",
                    n + 1,
                    a.source,
                    a.external_id,
                    value["pattern"].as_str().unwrap_or(""),
                    value["valid_from"].as_str().unwrap_or(""),
                    value["valid_until"]
                        .as_str()
                        .unwrap_or("未注明 / unspecified"),
                    a.url.as_deref().unwrap_or(""),
                    a.evidence_id
                ));
                items.push(value.clone());
                ("included", Some(value))
            }
            Err(code) => {
                summary.push_str(&format!("\n{}. 跳过 / skipped  ·  {code}\n", n + 1));
                (code, None)
            }
        };
        // The position and one-way reference link an exclusion to the local
        // selection. No private name, source URL, original text or path leaves.
        rows.push(TraceRow {
            reference: if indicator.is_some() {
                reference.clone()
            } else {
                hash(reference)
            },
            reason: reason.into(),
            indicator,
        });
    }
    let included = items.len();
    let skipped = rows.len() - included;
    summary.push_str(&format!("\n纳入 / Included  {included}    跳过 / Skipped  {skipped}\n仅限核查，匹配结果需复核。 / Verify matches against the original sources.\n"));
    let fingerprint = digest("trace-v1", &rows)?;
    let bundle = (included > 0)
        .then(|| json!({"type":"bundle","id":id("bundle",&fingerprint),"objects":items}));
    let bytes = match &bundle {
        Some(v) => serde_json::to_vec(v)?.len(),
        None => 0,
    };
    if bytes > TRACE_LIMIT {
        return Err(error_detail(
            "batch_size",
            json!({"bytes":bytes,"max":TRACE_LIMIT}),
        ));
    }
    Ok(TracePreview {
        rows,
        fingerprint,
        bundle,
        summary,
        included,
        skipped,
        bytes,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Delivery {
    pub result: String,
    pub name: String,
    pub files: BTreeMap<String, String>,
    pub included: usize,
    pub skipped: usize,
    pub at: Time,
}
fn verify_directory(path: &Path) -> Result<()> {
    checked_dir(path)?;
    if !path.is_absolute()
        || path.ancestors().any(|p| p.is_symlink())
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(err("unsafe_path"));
    }
    Ok(())
}
fn unique_dir(parent: &Path, name: &str) -> Result<(PathBuf, String)> {
    verify_directory(parent)?;
    for n in 0..999 {
        let stem = if n == 0 {
            name.into()
        } else {
            format!("{name}-{n}")
        };
        let path = parent.join(&stem);
        match fs::create_dir(&path) {
            Ok(()) => return Ok((path, stem)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(err("file_exists"))
}
fn exchange_status(
    db: &Connection,
    rid: &str,
    at: Time,
    kind: &str,
    fingerprint: &str,
    result: &str,
) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO artifact(id,object,kind,digest,at,result) VALUES(?,?,?,?,?,?)",
        params![
            rid,
            fingerprint,
            kind,
            fingerprint,
            at.timestamp_micros(),
            result
        ],
    )?;
    audit(db, at, kind, fingerprint, result)
}
impl Store {
    pub fn trace_preview(&self, ids: &[String], at: Time) -> Result<TracePreview> {
        trace_plan(&self.db, ids, at)
    }
    pub fn export_trace(
        &mut self,
        request: &str,
        ids: &[String],
        fingerprint: &str,
        dir: &Path,
        at: Time,
    ) -> Result<Delivery> {
        let request_hash = digest("trace", &(ids, fingerprint))?;
        let saved = once(&mut self.db, request, &request_hash, at, |tx| {
            let preview = trace_plan(tx, ids, at)?;
            if preview.fingerprint != fingerprint {
                return Err(err("preview_changed"));
            }
            let (path, name) = unique_dir(dir, &format!("Argus-Trace-{}", &fingerprint[..12]))?;
            let mut files = BTreeMap::new();
            let write =
                |files: &mut BTreeMap<String, String>, file: &str, data: &[u8]| -> Result<()> {
                    atomic_new(&path.join(file), data)?;
                    files.insert(file.into(), hash(data));
                    Ok(())
                };
            if let Some(v) = &preview.bundle {
                write(&mut files, "indicators.json", &serde_json::to_vec(v)?)?;
            }
            write(&mut files, "summary.txt", preview.summary.as_bytes())?;
            let manifest = json!({"format":"STIX 2.1","at":stamp(at),"included":preview.included,"skipped":preview.skipped,
                "bytes":preview.bytes,"fingerprint":fingerprint,"records":preview.rows,"files":files,"failed":0,"retry":[]});
            write(
                &mut files,
                "manifest.json",
                &serde_json::to_vec_pretty(&manifest)?,
            )?;
            exchange_status(tx, request, at, "trace", fingerprint, "saved")?;
            Ok(Delivery {
                result: "saved".into(),
                name,
                files,
                included: preview.included,
                skipped: preview.skipped,
                at,
            })
        });
        if let Err(e) = &saved
            && valid_id(request)
        {
            exchange_status(&self.db, request, at, "trace", &hash(fingerprint), &e.code)?
        }
        saved
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchivePreview {
    pub reference: String,
    pub document: Publication,
    pub index: Value,
    pub stem: String,
    pub fingerprint: String,
}
fn archive_plan(db: &Connection, reference: &str) -> Result<ArchivePreview> {
    use Style::*;
    let a = revision(db, reference)?;
    if a.kind != Kind::Paper || !public_copy(&a, db)? {
        return Err(err("archive_restricted"));
    }
    let p: Preferences = setting(db, "preferences")?;
    let label = |cn: &'static str, en: &'static str| if p.locale == "en" { en } else { cn };
    let mut doc = Publication {
        included: 1,
        ..Default::default()
    };
    let m = &a.meta;
    let authors: Vec<String> = serde_json::from_value(m["authors"].clone()).unwrap_or_default();
    let version = m["version"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| (a.revision > 0).then(|| a.revision.to_string()));
    let mut locators = vec![];
    doc.add(Title, &a.title);
    let unknown = label("未知", "Unknown");
    doc.add(
        Caption,
        format!(
            "{}  /  {} {}  /  {}",
            label("研究卡", "Research card"),
            label("版本", "Edition"),
            version.as_deref().unwrap_or(unknown),
            a.observed_at.to_rfc3339()
        ),
    );
    doc.add(
        Body,
        if authors.is_empty() {
            label("作者未知", "Unknown authors").into()
        } else {
            authors.join(", ")
        },
    );
    if !a.text.is_empty() && m["pages"].as_array().is_none_or(Vec::is_empty) {
        doc.add(Heading, label("摘要与摘录", "Abstract and excerpts"));
        doc.add(Body, &a.text);
    }
    let pages: Vec<PhysicalPage> = serde_json::from_value(m["pages"].clone()).unwrap_or_default();
    if let Some(digest) = m["pdf"].as_str() {
        load_pdf(db, digest)?;
    }
    for (key, cn, en) in [
        ("question", "研究问题", "Research question"),
        ("method", "研究方法", "Method"),
        ("dataset", "数据集", "Dataset"),
        ("baseline", "基线", "Baseline"),
        ("metrics", "指标", "Metrics"),
        ("conclusion", "主要结论", "Conclusion"),
        ("scope", "适用边界", "Scope"),
        ("reproduction", "复现条件", "Reproduction"),
        ("limitations", "局限", "Limitations"),
        ("practice", "工程用途", "Practical value"),
        (
            "priority",
            "作者建议的阅读优先级",
            "Author's reading priority",
        ),
    ] {
        let name = label(cn, en);
        if m["fields"][key].is_null() {
            doc.add(Body, format!("{name} · {unknown}"));
            continue;
        }
        let passage: Passage = serde_json::from_value(m["fields"][key].clone())?;
        if hash(&passage.text) != passage.quote_hash {
            return Err(err("invalid_evidence"));
        }
        doc.add(Heading, name);
        doc.add(Body, passage.text.as_str());
        if let Some(n) = passage.physical {
            let page = pages
                .iter()
                .find(|p| p.physical == n)
                .ok_or_else(|| err("invalid_evidence"))?;
            if page
                .text
                .chars()
                .skip(passage.start)
                .take(passage.end.saturating_sub(passage.start))
                .collect::<String>()
                != passage.text
            {
                return Err(err("invalid_evidence"));
            }
            doc.add(
                Caption,
                format!(
                    "{} {n}  /  {} {}  /  {}–{}",
                    label("物理页", "Physical page"),
                    label("印刷页", "Printed page"),
                    passage.printed.as_deref().unwrap_or(unknown),
                    passage.start,
                    passage.end
                ),
            );
        } else {
            doc.add(Caption, &passage.locator)
        }
        locators.push(json!({"field":key,"page":passage.physical,"printed":passage.printed,"start":passage.start,"end":passage.end,"sha256":passage.quote_hash}));
    }
    doc.add(Heading, label("资料来源", "Source"));
    doc.add(Body, format!("{}  /  {}", a.source, a.external_id));
    if let Some(u) = &a.url {
        doc.add(Link, u)
    }
    doc.add(
        Caption,
        format!("{}  /  {}", label("证据", "Evidence"), reference),
    );
    if let Some(license) = m["license"].as_str() {
        doc.add(Caption, license)
    }
    let document = doc.seal()?;
    let index = json!({"schema":"argus.paper.v1","title":a.title,"version":version,"authors":authors,
        "reference":reference,"source":a.source,"external_id":a.external_id,"doi":m["doi"],"arxiv":m["arxiv"],
        "url":a.url,"published_at":a.published_at,"observed_at":a.observed_at,"pages":pages.iter().map(|p|
        json!({"physical":p.physical,"printed":p.printed})).collect::<Vec<_>>(),"passages":locators,"original_sha256":m["pdf"]});
    if private_fragment(&encode(&index)?) {
        return Err(err("private_evidence"));
    }
    let fingerprint = digest("card", &(reference, &document.fingerprint, &index))?;
    let stem = format!("Argus-Paper-{}", &fingerprint[..14]);
    Ok(ArchivePreview {
        reference: reference.into(),
        document,
        index,
        stem,
        fingerprint,
    })
}

struct Grant {
    path: PathBuf,
    handle: same_file::Handle,
    key: String,
}
impl Grant {
    fn check(&self) -> Result<()> {
        verify_directory(&self.path)?;
        if same_file::Handle::from_path(&self.path)? != self.handle {
            return Err(err("folder_changed"));
        }
        Ok(())
    }
}
/// Native chooser grants expire at process exit and never enter backups.
#[derive(Default)]
pub struct ArchiveFolders(Mutex<BTreeMap<String, Grant>>);
impl ArchiveFolders {
    pub fn allow(&self, workspace: &str, path: &Path) -> Result<String> {
        verify_directory(path)?;
        let handle = same_file::Handle::from_path(path)?;
        let key = hash(path.as_os_str().as_encoded_bytes());
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| err("unsafe_path"))?
            .to_owned();
        self.0.lock().map_err(|_| err("busy"))?.insert(
            workspace.into(),
            Grant {
                path: path.into(),
                handle,
                key,
            },
        );
        Ok(name)
    }
    pub fn label(&self, workspace: &str) -> Result<Option<String>> {
        Ok(self
            .0
            .lock()
            .map_err(|_| err("busy"))?
            .get(workspace)
            .and_then(|g| g.path.file_name())
            .and_then(|s| s.to_str())
            .map(str::to_string))
    }
    pub fn revoke(&self, workspace: &str) -> Result<()> {
        self.0.lock().map_err(|_| err("busy"))?.remove(workspace);
        Ok(())
    }
}
impl Store {
    pub fn archive_preview(&self, reference: &str) -> Result<ArchivePreview> {
        archive_plan(&self.db, reference)
    }
    pub fn archive_paper(
        &mut self,
        request: &str,
        reference: &str,
        fingerprint: &str,
        at: Time,
        folders: &ArchiveFolders,
    ) -> Result<Delivery> {
        let workspace = self.id()?;
        let plan = archive_plan(&self.db, reference)?;
        if plan.fingerprint != fingerprint {
            return Err(err("preview_changed"));
        }
        let bytes = plan.document.render(Format::Pdf)?;
        let pdf_hash = hash(&bytes);
        let grants = folders.0.lock().map_err(|_| err("busy"))?;
        let grant = grants
            .get(&workspace)
            .ok_or_else(|| err("folder_required"))?;
        grant.check()?;
        let request_hash = digest("archive", &(&grant.key, reference, fingerprint))?;
        let result = once(&mut self.db, request, &request_hash, at, |tx| {
            if archive_plan(tx, reference)?.fingerprint != fingerprint {
                return Err(err("preview_changed"));
            }
            let old:Option<(String,String,String,String)>=tx.query_row("SELECT stem,pdf_hash,json_hash,manifest FROM archive_entry WHERE folder_key=? AND digest=?",
                params![grant.key,fingerprint],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
            let mut index = plan.index.clone();
            index["archived_at"] = json!(stamp(at));
            index["card_sha256"] = json!(pdf_hash);
            index["digest"] = json!(fingerprint);
            if let Some((stem, sha, js, manifest)) = old
                && stem.starts_with(&plan.stem)
                && stem.chars().all(|c| c == '-' || c.is_ascii_alphanumeric())
                && read_selected(&grant.path.join(format!("{stem}.pdf")), MAX_DOWNLOAD)
                    .is_ok_and(|d| hash(d) == sha)
                && read_selected(&grant.path.join(format!("{stem}.json")), MAX_DOWNLOAD)
                    .is_ok_and(|d| hash(d) == js)
            {
                let mut prior: Delivery = decode(&manifest)?;
                prior.at = at;
                prior.result = "duplicate".into();
                prior.included = 0;
                prior.skipped = 1;
                exchange_status(tx, request, at, "aether", fingerprint, "duplicate")?;
                return Ok(prior);
            }
            // Commit the complete sidecar first. If interrupted before the PDF
            // appears, the next request can safely complete the same pair.
            for n in 0..999 {
                let stem = if n == 0 {
                    plan.stem.clone()
                } else {
                    format!("{}-{n}", plan.stem)
                };
                grant.check()?;
                let pdf_name = format!("{stem}.pdf");
                let json_name = format!("{stem}.json");
                let path = grant.path.join(&pdf_name);
                let side = grant.path.join(&json_name);
                if path.is_symlink() || side.is_symlink() {
                    continue;
                }
                index["file"] = json!(pdf_name);
                let mut metadata = serde_json::to_vec_pretty(&index)?;
                let mut duplicate = false;
                if side.exists() {
                    let Ok(data) = read_selected(&side, MAX_DOWNLOAD) else {
                        continue;
                    };
                    let Ok(mut existing) = serde_json::from_slice::<Value>(&data) else {
                        continue;
                    };
                    if existing
                        .get("archived_at")
                        .and_then(Value::as_str)
                        .is_none_or(|s| s.parse::<Time>().is_err())
                    {
                        continue;
                    }
                    existing["archived_at"] = index["archived_at"].clone();
                    if existing != index {
                        continue;
                    }
                    metadata = data;
                    if path.exists() {
                        if !read_selected(&path, MAX_DOWNLOAD)
                            .is_ok_and(|data| hash(data) == pdf_hash)
                        {
                            continue;
                        }
                        duplicate = true;
                    }
                } else {
                    if path.exists() {
                        continue;
                    }
                    atomic_new(&side, &metadata)?;
                }
                grant.check()?;
                if !duplicate {
                    atomic_new(&path, &bytes)?
                }
                let js = hash(&metadata);
                let delivery = Delivery {
                    result: if duplicate { "duplicate" } else { "saved" }.into(),
                    name: stem.clone(),
                    files: BTreeMap::from([(pdf_name, pdf_hash.clone()), (json_name, js.clone())]),
                    included: usize::from(!duplicate),
                    skipped: usize::from(duplicate),
                    at,
                };
                tx.execute("INSERT INTO archive_entry VALUES(?,?,?,?,?,?,?) ON CONFLICT(folder_key,digest) DO UPDATE SET stem=excluded.stem,pdf_hash=excluded.pdf_hash,json_hash=excluded.json_hash,manifest=excluded.manifest,at=excluded.at",
                params![grant.key,fingerprint,stem,pdf_hash,js,encode(&delivery)?,at.timestamp_micros()])?;
                exchange_status(tx, request, at, "aether", fingerprint, &delivery.result)?;
                return Ok(delivery);
            }
            Err(err("file_exists"))
        });
        if let Err(e) = &result
            && valid_id(request)
        {
            exchange_status(&self.db, request, at, "aether", fingerprint, &e.code)?
        }
        result
    }
}
