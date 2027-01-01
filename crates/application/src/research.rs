//! Local research library. Identifiers and explicit cross-references can join
//! editions. Title proximity is used solely for suggestions.
use crate::*;
use argus_domain::{Article, Kind, normalize, stable};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::LazyLock,
};

pub const PAPER_FIELDS: [&str; 11] = [
    "question",
    "method",
    "dataset",
    "baseline",
    "metrics",
    "conclusion",
    "scope",
    "reproduction",
    "limitations",
    "practice",
    "priority",
];
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PaperMeta {
    pub title: String,
    pub authors: Vec<String>,
    pub doi: String,
    pub arxiv: String,
    pub url: String,
    pub venue: String,
    pub version: String,
    pub published_at: Option<Time>,
    pub summary: String,
    pub fields: BTreeMap<String, String>,
    pub interpretation: String,
    pub license: String,
    pub formal: bool,
    pub retain_text: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Passage {
    pub text: String,
    pub locator: String,
    pub physical: Option<u32>,
    pub printed: Option<String>,
    pub start: usize,
    pub end: usize,
    pub quote_hash: String,
}
impl Passage {
    fn metadata(name: &str, value: &str) -> Self {
        Self {
            text: value.into(),
            locator: format!("/fields/{name}"),
            physical: None,
            printed: None,
            start: 0,
            end: value.chars().count(),
            quote_hash: hash(value),
        }
    }
}
pub fn extract_fields(doc: &Extracted) -> BTreeMap<String, Passage> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^\s*(?:[0-9.]+\s*)?(research questions?|question|research problem|研究问题|方法|研究方法|methods?|methodology|dataset[s]?|data set[s]?|数据集|baseline[s]?|基线|metrics?|指标|主要结论|结论|conclusions?|findings?|scope|applicability|适用边界|适用范围|复现条件|reproduc(?:tion|ibility)|limitations?|局限性?|工程用途|实践价值|practice|practical implications|reading priority|阅读优先级)\s*(?:[:：]\s*|$)").unwrap()
    });
    let mut fields = BTreeMap::new();
    for p in &doc.pages {
        if p.warnings.iter().any(|s| {
            matches!(
                s.as_str(),
                "no_text" | "check_encoding" | "check_reading_order"
            )
        }) {
            continue;
        }
        let mut offset = 0;
        for line in p.text.split_inclusive('\n') {
            let start = offset;
            offset += line.len();
            let Some(c) = HEADER.captures(line.trim_end()) else {
                continue;
            };
            let name = match c[1].to_lowercase().as_str() {
                "研究问题" | "research question" | "research questions" | "question"
                | "research problem" => "question",
                "方法" | "研究方法" | "method" | "methods" | "methodology" => "method",
                "dataset" | "datasets" | "data set" | "data sets" | "数据集" => "dataset",
                "baseline" | "baselines" | "基线" => "baseline",
                "metric" | "metrics" | "指标" => "metrics",
                "主要结论" | "结论" | "conclusion" | "conclusions" | "finding" | "findings" => {
                    "conclusion"
                }
                "scope" | "applicability" | "适用范围" | "适用边界" => "scope",
                "复现条件" | "reproduction" | "reproducibility" => "reproduction",
                "limitations" | "limitation" | "局限" | "局限性" => "limitations",
                "reading priority" | "阅读优先级" => "priority",
                _ => "practice",
            };
            if fields.contains_key(name) {
                continue;
            }
            let rest = &p.text[start + c.get(0).unwrap().end()..];
            let rest = rest.trim_start();
            let mut len = 0;
            for next in rest.split_inclusive('\n').take(12) {
                if next.trim().is_empty()
                    || HEADER.is_match(next.trim_end())
                    || len + next.len() > 1000
                {
                    break;
                }
                len += next.len();
                if next.trim_end().ends_with(['.', '?', '!', '。', '？', '！']) {
                    break;
                }
            }
            let quote = rest[..len].trim_end();
            if quote.is_empty() {
                continue;
            }
            let offset = p.text[..p.text.len() - rest.len()].chars().count();
            let end = offset + quote.chars().count();
            fields.insert(
                name.to_owned(),
                Passage {
                    text: quote.into(),
                    locator: format!("page:{}/chars:{offset}..{end}", p.physical),
                    physical: Some(p.physical),
                    printed: p.printed.clone(),
                    start: offset,
                    end,
                    quote_hash: hash(quote),
                },
            );
        }
    }
    fields
}
pub fn apply_identifier(m: &mut PaperMeta, raw: &str) -> Result<()> {
    let raw = raw.trim();
    let low = raw.to_ascii_lowercase();
    if low.starts_with("10.") || low.starts_with("doi:") || low.starts_with("https://doi.org/") {
        m.doi = low
            .trim_start_matches("doi:")
            .trim_start_matches("https://doi.org/")
            .trim()
            .to_owned();
    } else if low.starts_with("https://arxiv.org/abs/")
        || low.starts_with("https://arxiv.org/pdf/")
        || low.starts_with("arxiv:")
        || !low.contains("://")
    {
        m.arxiv = low
            .trim_start_matches("https://arxiv.org/abs/")
            .trim_start_matches("https://arxiv.org/pdf/")
            .trim_start_matches("arxiv:")
            .trim_end_matches(".pdf")
            .trim()
            .to_owned();
    } else {
        m.url = clean_url(raw).ok_or_else(|| err("invalid_url"))?;
    }
    Ok(())
}
fn make(mut m: PaperMeta, doc: Option<Extracted>, at: Time) -> Result<Article> {
    static DOI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^10\.\d{4,9}/[-._;()/a-z0-9:+]+$").unwrap());
    static ARXIV: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([0-9]{4}\.[0-9]{4,5}|[a-z.-]+/[0-9]{7})(?:v([1-9][0-9]*))?$").unwrap()
    });
    if m.title.len() > 8192
        || m.authors.len() > 128
        || m.authors.iter().any(|s| !valid_id(s))
        || m.venue.len() > 512
        || m.version.len() > 80
        || m.license.len() > 512
        || m.fields.len() > 11
        || m.interpretation.len() > 8000
        || m.summary.len() > 50_000
    {
        return Err(err("invalid_metadata"));
    }
    if m.fields
        .iter()
        .any(|(k, v)| !PAPER_FIELDS.contains(&k.as_str()) || v.len() > 4096)
    {
        return Err(err("invalid_metadata"));
    }
    let mut ids = vec![];
    m.doi = m
        .doi
        .trim()
        .to_lowercase()
        .trim_start_matches("doi:")
        .trim_start_matches("https://doi.org/")
        .trim()
        .into();
    m.arxiv = m
        .arxiv
        .trim()
        .to_lowercase()
        .trim_start_matches("arxiv:")
        .trim_start_matches("https://arxiv.org/abs/")
        .trim()
        .into();
    if !m.doi.is_empty() {
        if !DOI.is_match(&m.doi) || m.doi.len() > 215 {
            return Err(err("invalid_doi"));
        }
        ids.push(format!("doi:{}", m.doi));
        if m.url.is_empty() {
            m.url = format!("https://doi.org/{}", m.doi)
        }
    }
    let mut revision = m
        .version
        .trim_start_matches('v')
        .parse::<u32>()
        .unwrap_or(0);
    if !m.arxiv.is_empty() {
        let c = ARXIV
            .captures(&m.arxiv)
            .ok_or_else(|| err("invalid_arxiv"))?;
        ids.push(format!("arxiv:{}", &c[1]));
        if let Some(v) = c.get(2) {
            revision = v.as_str().parse().map_err(|_| err("invalid_arxiv"))?;
            if m.version.is_empty() {
                m.version = format!("v{revision}")
            }
        }
        if m.url.is_empty() {
            m.url = format!("https://arxiv.org/abs/{}", m.arxiv)
        }
    }
    if !m.url.is_empty() {
        m.url = clean_url(&m.url)
            .filter(|s| !private_fragment(s))
            .ok_or_else(|| err("invalid_url"))?;
        ids.push(format!("url:{}", hash(&m.url)));
    }
    let mut warnings = vec![];
    let mut fields = BTreeMap::new();
    let mut pdf = None;
    let mut pages = vec![];
    if let Some(doc) = doc {
        if !m.retain_text {
            return Err(err("license_required"));
        }
        if m.title.trim().is_empty() {
            return Err(err("missing_title"));
        }
        ids.push(format!("pdf:{}", doc.digest));
        fields = extract_fields(&doc);
        pdf = Some(doc.digest);
        warnings = doc.warnings;
        pages = doc.pages;
    }
    if ids.is_empty() {
        if m.title.trim().is_empty() {
            return Err(err("missing_identity"));
        }
        ids.push(format!(
            "entry:{}",
            stable(&[
                &m.title,
                &encode(&m.authors)?,
                &m.venue,
                &m.version,
                &m.summary
            ])
        ));
    }
    if m.retain_text {
        for (k, v) in &m.fields {
            if !v.trim().is_empty() {
                fields
                    .entry(k.clone())
                    .or_insert_with(|| Passage::metadata(k, v));
            }
        }
    } else {
        m.summary.clear();
        m.interpretation.clear();
        warnings.push("metadata_only".into());
    }
    let mut a = article(if m.formal { "journal" } else { "research" }, &ids[0], at);
    a.kind = Kind::Paper;
    a.aliases = ids.iter().skip(1).cloned().collect();
    a.title = if m.title.trim().is_empty() {
        if !m.url.is_empty() {
            m.url.clone()
        } else {
            ids[0].clone()
        }
    } else {
        m.title.trim().into()
    };
    a.text = if m.summary.is_empty() {
        fields
            .values()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        m.summary
    };
    a.url = (!m.url.is_empty()).then_some(m.url);
    a.revision = revision;
    a.published_at = m.published_at;
    a.meta = json!({"authors":m.authors,"venue":m.venue,"doi":m.doi,"arxiv":m.arxiv,"formal":m.formal,"license":m.license,"version":m.version,
        "identifiers":ids,"fields":fields,"interpretation":m.interpretation,"pdf":pdf,"warnings":warnings,"pages":pages});
    finish(a)
}

fn bibtex(input: &str, retain: bool) -> Result<Vec<PaperMeta>> {
    // A bounded BibTeX subset. Nested braces and quoted strings are handled,
    // macros and file references are never evaluated.
    static ENTRY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^\s*@([a-z]+)\s*\{\s*[^,]{1,256},").unwrap());
    static KEY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^\s*,?\s*([a-z][\w-]*)\s*=\s*").unwrap());
    let mut input = input.trim_start();
    let mut result = vec![];
    while !input.is_empty() {
        let item = ENTRY
            .captures(input)
            .ok_or_else(|| err("invalid_bibliography"))?;
        let kind = item[1].to_ascii_lowercase();
        input = &input[item[0].len()..];
        let mut data = BTreeMap::new();
        loop {
            input = input.trim_start().trim_start_matches(',').trim_start();
            if let Some(rest) = input.strip_prefix('}') {
                input = rest.trim_start();
                break;
            }
            let cap = KEY
                .captures(input)
                .ok_or_else(|| err("invalid_bibliography"))?;
            let key = cap[1].to_ascii_lowercase();
            input = &input[cap[0].len()..];
            let first = input
                .chars()
                .next()
                .ok_or_else(|| err("invalid_bibliography"))?;
            let field = if matches!(first, '{' | '"') {
                let mut depth = 0;
                let mut found = None;
                let mut escaped = false;
                for (pos, c) in input.char_indices().skip(1) {
                    if escaped {
                        escaped = false;
                        continue;
                    }
                    match c {
                        '\\' => escaped = true,
                        '{' => depth += 1,
                        '}' if depth > 0 => depth -= 1,
                        '}' if first == '{' => {
                            found = Some(pos);
                            break;
                        }
                        '"' if first == '"' && depth == 0 => {
                            found = Some(pos);
                            break;
                        }
                        _ => {}
                    }
                }
                let pos = found.ok_or_else(|| err("invalid_bibliography"))?;
                let raw = &input[1..pos];
                input = &input[pos + 1..];
                raw
            } else {
                let pos = input
                    .find([',', '}'])
                    .ok_or_else(|| err("invalid_bibliography"))?;
                let raw = &input[..pos];
                input = &input[pos..];
                if !raw.trim().chars().all(|c| c.is_ascii_digit()) {
                    return Err(err("unsupported_bibtex_macro"));
                }
                raw
            };
            if data.len() > 128 || field.len() > 50_000 {
                return Err(err("invalid_bibliography"));
            }
            data.insert(
                key,
                field.trim().replace(['{', '}'], "").replace("\\&", "&"),
            );
        }
        let get = |k: &str| data.get(k).cloned().unwrap_or_default();
        result.push(PaperMeta {
            title: get("title"),
            authors: get("author")
                .split(" and ")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
            venue: [get("journal"), get("booktitle"), get("publisher")]
                .into_iter()
                .find(|v| !v.is_empty())
                .unwrap_or_default(),
            doi: get("doi"),
            arxiv: get("eprint"),
            url: get("url"),
            summary: get("abstract"),
            version: get("year"),
            retain_text: retain,
            formal: matches!(kind.as_str(), "article" | "inproceedings" | "incollection"),
            ..Default::default()
        });
        if result.len() > 1000 {
            return Err(err("too_many_items"));
        }
    }
    Ok(result)
}
pub fn parse_papers(
    opts: &ImportOptions,
    bytes: &[u8],
    at: Time,
    pdf: fn(&[u8]) -> Result<Extracted>,
) -> Result<Parsed> {
    let mut result = Parsed::default();
    if opts.format == "paper_pdf" {
        if !opts.paper.retain_text {
            return Err(err("license_required"));
        }
        result
            .batch
            .articles
            .push(make(opts.paper.clone(), Some(pdf(bytes)?), at)?);
        return Ok(result);
    }
    let input = std::str::from_utf8(bytes)
        .map_err(|_| err("invalid_encoding"))?
        .trim_start_matches('\u{feff}');
    let mut rows = match opts.format.as_str() {
        "paper_id" => {
            let mut m = opts.paper.clone();
            apply_identifier(&mut m, input)?;
            vec![m]
        }
        "bibliography" => bibtex(input, opts.paper.retain_text)?,
        "paper_json" => {
            if input.trim_start().starts_with('[') {
                decode(input)?
            } else {
                vec![decode(input)?]
            }
        }
        _ => return Err(err("unsupported_format")),
    };
    if rows.len() > 1000 {
        return Err(err("too_many_items"));
    }
    for (i, m) in rows.iter_mut().enumerate() {
        m.retain_text = opts.paper.retain_text;
        match make(std::mem::take(m), None, at) {
            Ok(a) => result.batch.articles.push(a),
            Err(e) => result.issues.push(Issue {
                row: i + 1,
                code: e.code,
            }),
        }
    }
    Ok(result)
}

fn identifiers(a: &Article) -> BTreeSet<&str> {
    std::iter::once(a.external_id.as_str())
        .chain(a.aliases.iter().map(String::as_str))
        .filter(|id| {
            ["doi:", "arxiv:", "url:", "pdf:", "entry:"]
                .iter()
                .any(|prefix| id.starts_with(prefix))
                && valid_id(id)
        })
        .collect()
}
pub(crate) fn paper_target(db: &Connection, a: &Article) -> Result<Option<String>> {
    if a.kind != Kind::Paper {
        return Ok(None);
    }
    let mut targets = BTreeSet::new();
    for name in identifiers(a) {
        let mut q=db.prepare_cached("SELECT DISTINCT event_id FROM study_identifier i JOIN event_ref e ON e.ref=i.ref WHERE i.identifier=? LIMIT 2")?;
        for item in q.query_map([name], |row| row.get::<_, String>(0))? {
            targets.insert(item?);
        }
    }
    // Contradictory identifiers become candidates instead of a forced merge.
    Ok(if targets.len() == 1 {
        targets.pop_first()
    } else {
        None
    })
}
pub(crate) fn index_paper(db: &Connection, a: &Article) -> Result<()> {
    if a.kind == Kind::Paper {
        for name in identifiers(a) {
            db.prepare_cached("INSERT OR IGNORE INTO study_identifier VALUES(?,?)")?
                .execute(params![name, a.evidence_id])?;
        }
    }
    Ok(())
}
pub(crate) fn migrate_papers(db: &Connection) -> Result<()> {
    let mut q =
        db.prepare("SELECT body FROM revision WHERE json_extract(body,'$.kind')='paper'")?;
    for raw in q.query_map([], |r| r.get::<_, String>(0))? {
        index_paper(db, &decode(&raw?)?)?
    }
    Ok(())
}
pub(crate) fn managed_objects(db: &Connection) -> Result<PathBuf> {
    let directory = db
        .path()
        .map(std::path::Path::new)
        .and_then(std::path::Path::parent)
        .ok_or_else(|| err("missing_workspace"))?
        .join("objects");
    private_dir(&directory)?;
    Ok(directory)
}
pub(crate) fn load_pdf(db: &Connection, digest: &str) -> Result<Vec<u8>> {
    if digest.len() != 64 || !digest.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(err("broken_attachment"));
    }
    let data = read_selected(&managed_objects(db)?.join(digest), MAX_DOWNLOAD)
        .map_err(|_| err("broken_attachment"))?;
    if hash(&data) != digest {
        return Err(err("broken_attachment"));
    }
    Ok(data)
}
pub(crate) fn store_pdf(db: &Connection, digest: &str, data: &[u8]) -> Result<()> {
    if hash(data) != digest {
        return Err(err("file_changed"));
    }
    let object = managed_objects(db)?.join(digest);
    if !object.exists() {
        match atomic_new(&object, data) {
            Ok(()) => {}
            Err(e) if e.code == "file_exists" => {}
            Err(e) => return Err(e),
        }
    }
    if hash(read_selected(&object, MAX_DOWNLOAD)?) != digest {
        return Err(err("broken_attachment"));
    }
    Ok(())
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Recommendation {
    pub score: usize,
    pub topics: Vec<String>,
    pub reasons: Vec<String>,
    pub interpretation: String,
    pub practice: String,
}
pub fn recommend(a: &Article, p: &Preferences) -> Recommendation {
    let text = normalize(&format!(
        "{} {} {}",
        a.title,
        a.text,
        a.meta["venue"].as_str().unwrap_or("")
    ));
    let mut score = 0;
    let mut reasons = vec![];
    let mut topics = vec![];
    let zh = p.locale != "en";
    let language = |cn: &str, en: &str| if zh { cn.to_owned() } else { en.to_owned() };
    let mut guide = String::new();
    let mut application = String::new();
    for (cn, en, keys, why, practice) in [
        (
            "云安全",
            "Cloud security",
            &["cloud", "云安全", "kubernetes", "aws", "azure", "gcp"][..],
            "关注研究如何划分云资源与租户边界，核对证据来自真实部署还是实验环境。",
            "在测试项目对照现有云变更日志，检查证据来源与时间是否可追溯。",
        ),
        (
            "系统安全",
            "Systems security",
            &[
                "systems",
                "system security",
                "操作系统",
                "系统安全",
                "linux",
                "kernel",
                "windows",
            ][..],
            "对照研究的操作系统、版本和默认配置，判断结论适用于哪些部署。",
            "先在同一维护分支的测试环境复核兼容性与资源开销。",
        ),
        (
            "网络安全",
            "Network security",
            &["network", "网络", "traffic"][..],
            "核对网络边界、观测点与流量采样方法。",
            "检查现有观测点能否提供文中需要的证据。",
        ),
        (
            "身份安全",
            "Identity",
            &["identity", "authentication", "认证", "身份"][..],
            "辨别身份、设备和会话三种证据的适用范围。",
            "逐项核对身份日志的可见范围与保存周期。",
        ),
        (
            "检测与响应",
            "Detection and response",
            &["incident", "detection", "response", "检测", "响应"][..],
            "将检测效果与处置结果分开，注意误报与漏报的统计口径。",
            "在隔离样本上核对告警去重和复核流程。",
        ),
    ] {
        if keys.iter().any(|k| text.contains(k)) {
            topics.push(language(cn, en));
            score += 2;
            if guide.is_empty() {
                guide = language(
                    why,
                    "Check the evidence, experimental scope and deployment assumptions.",
                );
                application = language(
                    practice,
                    "Confirm applicability on a representative test project.",
                );
            }
            if p.topics.iter().any(|s| {
                keys.iter().any(|k| normalize(s).contains(k))
                    || normalize(s) == normalize(en)
                    || s == cn
            }) {
                score += 5;
                reasons.push(language(cn, en));
            }
        }
    }
    if text.contains("security") || text.contains("安全") {
        score += 1
    }
    if p.topics.iter().any(|s| text.contains(&normalize(s))) {
        score += 3;
        reasons.push(language("命中关注词", "Matches a followed term"))
    }
    if reasons.is_empty() {
        reasons = topics.clone();
    }
    if reasons.is_empty() && score > 0 {
        reasons.push(language("安全研究", "Security research"))
    }
    if [
        "sponsored content",
        "advertorial",
        "营销推广",
        "sponsored post",
    ]
    .iter()
    .any(|s| text.contains(s))
        || a.withdrawn
    {
        score = 0;
        reasons.clear()
    }
    if !a.meta["interpretation"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        guide = a.meta["interpretation"].as_str().unwrap_or("").to_string()
    }
    if let Some(practice) = a.meta["fields"]["practice"]["text"].as_str() {
        application = practice.to_owned()
    }
    if guide.is_empty() {
        guide = language(
            "证据有限，先核对原文、研究问题与局限。",
            "Limited evidence. Check the original question and limitations.",
        )
    }
    if application.is_empty() {
        application = language(
            "待核实工程适用性。",
            "Practical applicability is unconfirmed.",
        )
    }
    Recommendation {
        score,
        topics,
        reasons,
        interpretation: guide,
        practice: application,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudySummary {
    pub event_id: String,
    pub title: String,
    pub authors: Vec<String>,
    pub observed_at: Time,
    pub versions: usize,
    pub recommended: Recommendation,
    pub starred: bool,
    pub warnings: Vec<String>,
    pub reference: String,
}
impl Store {
    pub fn studies(&self, q: &str, favorites: bool, offset: usize) -> Result<Vec<StudySummary>> {
        if q.len() > 512 || offset > 10_000_000 {
            return Err(err("invalid_query"));
        }
        let pref = self.preferences()?;
        let mut stmt=self.db.prepare_cached("SELECT e.id, json_remove(r.body,'$.meta.pages'),(SELECT count(*) FROM event_ref f WHERE f.event_id=e.id),
            coalesce((SELECT kind FROM note WHERE event_id=e.id AND kind IN ('star','unstar') ORDER BY at DESC,rowid DESC LIMIT 1),'')
            FROM event_view e JOIN revision r ON r.id=e.current WHERE json_extract(r.body,'$.kind')='paper'
            AND (?1='' OR instr(lower(e.body),lower(?1))>0 OR EXISTS(SELECT 1 FROM event_ref f JOIN revision v ON f.ref=v.id WHERE f.event_id=e.id AND instr(lower(v.body),lower(?1))>0)) ORDER BY e.latest DESC,e.id")?;
        let mut records = stmt.query([q])?;
        let mut entries = vec![];
        while let Some(r) = records.next()? {
            let starred = r.get::<_, String>(3)? == "star";
            if favorites && !starred {
                continue;
            }
            let a: Article = decode(&r.get::<_, String>(1)?)?;
            let recommended = recommend(&a, &pref);
            entries.push(StudySummary {
                event_id: r.get(0)?,
                reference: a.evidence_id,
                title: a.title,
                authors: serde_json::from_value(a.meta["authors"].clone()).unwrap_or_default(),
                observed_at: a.observed_at,
                versions: r.get(2)?,
                recommended,
                starred,
                warnings: serde_json::from_value(a.meta["warnings"].clone()).unwrap_or_default(),
            })
        }
        entries.sort_by_key(|v| std::cmp::Reverse(v.recommended.score));
        Ok(entries.into_iter().skip(offset).take(101).collect())
    }
}

impl Store {
    // Titles suggest a review, never identity. Character trigrams cover both
    // CJK titles and English variations without a language-specific tokenizer.
    pub fn study(&self, id: &str, at: Time) -> Result<Value> {
        let detail = self.detail(id, at, false)?;
        let current = detail
            .frame
            .events
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| err("not_found"))?;
        let pref = self.preferences()?;
        let mut guides = BTreeMap::new();
        let mut damaged = vec![];
        for a in &detail.articles {
            if a.kind != Kind::Paper {
                continue;
            }
            guides.insert(&a.evidence_id, recommend(a, &pref));
            if let Some(digest) = a.meta["pdf"].as_str()
                && load_pdf(&self.db, digest).is_err()
            {
                damaged.push(&a.evidence_id);
            }
        }
        if guides.is_empty() {
            return Err(err("not_found"));
        }
        let grams = |s: &str| {
            normalize(s)
                .chars()
                .filter(|c| c.is_alphanumeric())
                .take(500)
                .collect::<Vec<_>>()
                .windows(3)
                .map(|w| [w[0], w[1], w[2]])
                .collect::<BTreeSet<_>>()
        };
        let words = grams(&current.title);
        let mut similar = vec![];
        if !words.is_empty() {
            let mut q=self.db.prepare("SELECT e.id,json_extract(e.body,'$.title') FROM revision r JOIN event_view e ON e.current=r.id WHERE json_extract(r.body,'$.kind')='paper' AND e.id<>? ORDER BY e.latest DESC LIMIT 5000")?;
            for row in q.query_map([id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })? {
                let (candidate, title) = row?;
                let set = grams(&title);
                let score = 200 * set.intersection(&words).count() / (words.len() + set.len());
                if score >= 58 {
                    similar.push((score, candidate, title))
                }
            }
        }
        similar.sort_by_key(|(n, _, _)| std::cmp::Reverse(*n));
        similar.truncate(8);
        Ok(
            json!({"current":current.current,"articles":detail.articles,"notes":detail.notes,"recommended":guides,
            "damaged":damaged,"similar":similar}),
        )
    }
}
