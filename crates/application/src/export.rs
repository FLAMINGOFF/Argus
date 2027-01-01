//! One projection for all document formats. Source policy is checked once for
//! the preview and again under the write lock before publishing a new file.
use crate::*;
use argus_domain::Article;
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Pdf,
    Docx,
    Markdown,
}
impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Markdown => "md",
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    Title,
    Heading,
    Body,
    Caption,
    Link,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Block {
    pub style: Style,
    pub text: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Publication {
    pub blocks: Vec<Block>,
    pub included: usize,
    pub excluded: usize,
    pub fingerprint: String,
}
impl Publication {
    pub(crate) fn add(&mut self, style: Style, text: impl AsRef<str>) {
        let raw = text.as_ref();
        let text=raw.chars().filter(|c|!matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{ffff}'|'\u{fffe}')).map(|c| if c.is_control(){' '}else{c}).collect::<String>();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            self.blocks.push(Block { style, text })
        }
    }
    pub(crate) fn seal(mut self) -> Result<Self> {
        if self.blocks.is_empty()
            || self.blocks.iter().map(|b| b.text.len()).sum::<usize>() > 4 * 1024 * 1024
        {
            return Err(err("export_size"));
        }
        for b in &self.blocks {
            if private_fragment(&b.text) || (b.style == Style::Link && source_url(&b.text).is_err())
            {
                return Err(err("private_evidence"));
            }
        }
        self.fingerprint = digest("document-v1", &(&self.blocks, self.included, self.excluded))?;
        Ok(self)
    }
    pub fn render(&self, format: Format) -> Result<Vec<u8>> {
        if self.clone().seal()?.fingerprint != self.fingerprint {
            return Err(err("preview_changed"));
        }
        match format {
            Format::Pdf => pdf_render::render(self),
            Format::Docx => docx::render(self),
            Format::Markdown => {
                let mut md = String::new();
                for b in &self.blocks {
                    md.push_str(match b.style {
                        Style::Title => "# ",
                        Style::Heading => "## ",
                        _ => "",
                    });
                    if b.style == Style::Link {
                        md.push('<');
                        md.push_str(&b.text);
                        md.push('>');
                    } else {
                        // Literal external prose, never HTML, embedded media or Markdown instructions.
                        for c in b.text.chars() {
                            if "\\<>[]()*_!~|#\u{60}".contains(c) {
                                md.push('\\')
                            }
                            md.push(c);
                        }
                    }
                    md.push_str("\n\n")
                }
                Ok(md.into_bytes())
            }
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Permissions {
    pub reference: String,
    pub analysis: bool,
    pub exchange: bool,
    pub block_ai: bool,
    pub block_copy: bool,
}
pub(crate) fn withdrawn_now(db: &Connection, a: &Article) -> Result<bool> {
    if a.withdrawn {
        return Ok(true);
    }
    Ok(db
        .prepare_cached(
            "SELECT json_extract(body,'$.withdrawn') FROM revision WHERE document=?
        ORDER BY json_extract(body,'$.revision') DESC,observed DESC,seq DESC LIMIT 1",
        )?
        .query_row([a.document()], |r| r.get::<_, bool>(0))
        .optional()?
        .unwrap_or(false))
}
pub(crate) fn revision(db: &Connection, id: &str) -> Result<Article> {
    rows(db, "SELECT body FROM revision WHERE id=?", [id])?
        .pop()
        .ok_or_else(|| err("not_found"))
}
pub(crate) fn permissions(db: &Connection, id: &str) -> Result<Permissions> {
    let a = revision(db, id)?;
    let (block_ai, block_copy) = db
        .query_row(
            "SELECT block_ai,block_copy FROM use_control WHERE ref=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or_default();
    Ok(Permissions {
        reference: id.into(),
        analysis: a.public,
        exchange: a.redistributable,
        block_ai,
        block_copy,
    })
}
impl Store {
    pub fn uses(&self, id: &str) -> Result<Permissions> {
        permissions(&self.db, id)
    }
    pub fn restrict(
        &mut self,
        request: &str,
        id: &str,
        block_ai: bool,
        block_copy: bool,
        at: Time,
    ) -> Result<Permissions> {
        once(
            &mut self.db,
            request,
            &digest("permissions", &(id, block_ai, block_copy))?,
            at,
            |tx| {
                let before = permissions(tx, id)?;
                tx.execute("INSERT INTO use_control VALUES(?,?,?,?) ON CONFLICT(ref) DO UPDATE SET block_ai=excluded.block_ai,block_copy=excluded.block_copy,at=excluded.at",params![id,block_ai,block_copy,at.timestamp_micros()])?;
                if block_ai != before.block_ai {
                    if block_ai {
                        revoke_analyses(tx, Some(id), None)?;
                    }
                    audit(
                        tx,
                        at,
                        "use_ai",
                        id,
                        if block_ai {
                            "revoked"
                        } else {
                            "restore_import_policy"
                        },
                    )?
                }
                if block_copy != before.block_copy {
                    audit(
                        tx,
                        at,
                        "use_copy",
                        id,
                        if block_copy {
                            "revoked"
                        } else {
                            "restore_import_policy"
                        },
                    )?
                }
                permissions(tx, id)
            },
        )
    }
    pub fn publication(&self, id: &str) -> Result<Publication> {
        report_publication(&self.db, &self.report(id)?)
    }
}
fn report_publication(db: &Connection, r: &Report) -> Result<Publication> {
    use Style::*;
    let body = &r.body;
    let en = body.period.locale == "en";
    let l = |cn: &'static str, other: &'static str| if en { other } else { cn };
    let mut doc = Publication::default();
    let mut numbers = BTreeMap::new();
    let mut sources = vec![];
    for s in &body.sources {
        if !s.allowed || numbers.contains_key(&s.reference) {
            continue;
        }
        let a = revision(db, &s.reference)?;
        if !public_copy(&a, db)?
            || private_fragment(&s.event_id)
            || a.title != s.title
            || a.url != s.url
        {
            continue;
        }
        let i = sources.len() + 1;
        numbers.insert(&s.reference, i);
        sources.push((i, a));
    }
    doc.included = sources.len();
    doc.excluded = body.sources.len() - sources.len();
    doc.add(Title, &body.title);
    doc.add(
        Caption,
        format!(
            "{}  /  {}  /  {} {}  /  v{}",
            l("公开版", "Public copy"),
            body.period.key,
            l("生成于", "Generated"),
            r.at.to_rfc3339(),
            r.revision
        ),
    );
    doc.add(Heading, l("统计口径与覆盖", "Scope and coverage"));
    doc.add(
        Body,
        format!(
            "{}  –  {}  ·  {}",
            body.period.start.to_rfc3339(),
            body.period.cutoff.to_rfc3339(),
            body.period.zone
        ),
    );
    doc.add(Body,l("按首次观察时间统计，含起点，不含终点。相同事件合并，转载不重复计数。汇总数包含未获准公开的资料。","Observation window includes the start and excludes the cutoff. Reprints are counted once. Totals include non-public sources."));
    doc.add(
        Body,
        format!(
            "{} {}   /   {} {}   /   {} {}",
            l("首次观测", "New"),
            body.new_events,
            l("实质变化", "Changed"),
            body.changed,
            l("未结任务", "Open tasks"),
            body.open
        ),
    );
    doc.add(
        Body,
        format!(
            "{} {}   /   {} {}",
            l("可公开来源", "Publishable sources"),
            doc.included,
            l("受限或已撤回", "Restricted or withdrawn"),
            doc.excluded
        ),
    );
    doc.add(
        Body,
        if body.gaps.is_empty() {
            l(
                "窗口内各日均有成功记录，未确认所有来源完整。",
                "A successful import was recorded each day. Full coverage is not guaranteed.",
            )
            .to_owned()
        } else {
            format!(
                "{} · {}",
                l(
                    "缺少成功同步或导入记录，数据不足",
                    "Missing successful sync or import"
                ),
                date_ranges(&body.gaps)
            )
        },
    );
    if !body.trends.is_empty() {
        doc.add(Heading, l("月内变化", "Changes within the month"));
        for line in &body.trends {
            doc.add(Body, line)
        }
    }
    if body.new_events + body.changed == 0 {
        doc.add(
            Body,
            l(
                "本期没有符合条件的数据，不能据此判定安全。",
                "No matching data. This does not establish safety.",
            ),
        )
    }
    for section in body.sections.iter().skip(1) {
        if section.refs.is_empty() || section.refs.iter().any(|id| !numbers.contains_key(id)) {
            continue;
        }
        let cites = section
            .refs
            .iter()
            .map(|id| format!("[{}]", numbers[id]))
            .collect::<Vec<_>>()
            .join(" ");
        if private_fragment(&section.heading) || section.lines.iter().any(|s| private_fragment(s)) {
            continue;
        }
        doc.add(Heading, format!("{cites}  {}", section.heading));
        for line in &section.lines {
            // A local reading annotation or a custom workspace identifier is
            // not made shareable by granting distribution rights to a paper.
            if line.starts_with("阅读提示 ·") || line.starts_with("Reading guide ·") {
                continue;
            }
            doc.add(Body, line);
        }
    }
    doc.add(Heading, l("资料来源与证据", "Sources and evidence"));
    if sources.is_empty() {
        doc.add(
            Body,
            l(
                "本期无可公开的来源。",
                "No sources eligible for publication.",
            ),
        )
    }
    for (i, a) in sources {
        doc.add(
            Body,
            format!("[{i}]  {}  ·  {}  ·  {}", a.source, a.external_id, a.title),
        );
        doc.add(
            Caption,
            format!(
                "{} {}  /  {}",
                l("观察于", "Observed"),
                a.observed_at.to_rfc3339(),
                a.evidence_id
            ),
        );
        if let Some(u) = &a.url {
            doc.add(Link, u)
        }
        if a.source == "nvd" {
            doc.add(Caption, NVD_NOTICE)
        }
    }
    doc.seal()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub id: String,
    pub object: String,
    pub kind: String,
    pub digest: Option<String>,
    pub at: Time,
    pub result: String,
    pub bytes: Option<u64>,
}
impl Store {
    pub fn artifacts(&self) -> Result<Vec<Artifact>> {
        let mut q=self.db.prepare("SELECT id,object,kind,digest,at,result,bytes FROM artifact ORDER BY at DESC,rowid DESC LIMIT 100")?;
        let mut rs = q.query([])?;
        let mut files = vec![];
        while let Some(r) = rs.next()? {
            files.push(Artifact {
                id: r.get(0)?,
                object: r.get(1)?,
                kind: r.get(2)?,
                digest: r.get(3)?,
                at: from_micros(r.get(4)?)?,
                result: r.get(5)?,
                bytes: r.get(6)?,
            });
        }
        Ok(files)
    }
    pub fn export_report(
        &mut self,
        request: &str,
        id: &str,
        format: Format,
        fingerprint: &str,
        at: Time,
        host: &dyn Host,
    ) -> Result<Artifact> {
        if !valid_id(request) {
            return Err(err("missing_request_id"));
        }
        let report = self.report(id)?;
        let plan = report_publication(&self.db, &report)?;
        let key = digest("export_report", &(id, format, fingerprint))?;
        let kind = format.ext();
        if let Some((old, result, sha, size, time)) = self
            .db
            .query_row(
                "SELECT request_hash,result,digest,bytes,at FROM artifact WHERE id=?",
                [request],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                    ))
                },
            )
            .optional()?
        {
            if old != key {
                return Err(err("request_conflict"));
            }
            if result != "saved" {
                return Err(err(if result == "running" {
                    "busy"
                } else {
                    "retry_new_request"
                }));
            }
            return Ok(Artifact {
                id: request.into(),
                object: id.into(),
                kind: kind.into(),
                digest: sha,
                at: from_micros(time)?,
                result,
                bytes: size,
            });
        }
        if plan.fingerprint != fingerprint {
            return Err(err("preview_changed"));
        }
        self.db.execute("INSERT INTO artifact(id,object,kind,at,result,request_hash) VALUES(?,?,?,?,'running',?)",params![request,id,kind,at.timestamp_micros(),key])?;
        let run = || -> Result<Artifact> {
            let name = format!(
                "Argus-{}-v{}.{}",
                report.body.period.key.replace('/', "-"),
                report.revision,
                kind
            );
            let path = host.save_as(&name)?;
            validate_extension(&path, kind)?;
            let bytes = plan.render(format)?;
            let sha = hash(&bytes);
            let tx = self
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            if report_publication(&tx, &report)?.fingerprint != fingerprint {
                return Err(err("preview_changed"));
            }
            tx.execute(
                "UPDATE artifact SET digest=?,bytes=?,result='saved' WHERE id=?",
                params![sha, bytes.len(), request],
            )?;
            audit(&tx, at, "export_report", id, "saved")?;
            atomic_new(&path, &bytes)?;
            tx.commit()?;
            Ok(Artifact {
                id: request.into(),
                object: id.into(),
                kind: kind.into(),
                digest: Some(sha),
                at,
                result: "saved".into(),
                bytes: Some(bytes.len() as u64),
            })
        };
        let mut run = run;
        let result = run();
        if let Err(e) = &result {
            self.db.execute(
                "UPDATE artifact SET result=? WHERE id=?",
                params![e.code, request],
            )?;
            audit(&self.db, at, "export_report", id, &e.code)?;
        }
        result
    }
}
pub(crate) fn validate_extension(path: &Path, ext: &str) -> Result<()> {
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(ext))
    {
        return Err(err("extension_mismatch"));
    }
    Ok(())
}
