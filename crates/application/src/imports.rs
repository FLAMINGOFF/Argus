use crate::*;
use argus_domain::{Batch, parse_stream};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ImportOptions {
    pub format: String,
    pub project: String,
    pub scope: String,
    pub mapping: HashMap<String, String>,
    pub allow_analysis: bool,
    pub allow_exchange: bool,
    pub input: Option<String>,
    pub paper: PaperMeta,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Preview {
    pub id: String,
    pub hash: String,
    pub articles: usize,
    pub components: usize,
    pub unknown: usize,
    pub duplicates: usize,
    pub issues: Vec<Issue>,
    pub sample: Value,
    pub coverage: Vec<String>,
}
struct Pending {
    job: ImportJob,
    workspace: String,
    source: String,
    path: Option<PathBuf>,
    created: Instant,
    hash: String,
    parsed: Parsed,
}
#[derive(Default)]
pub struct Previews(Mutex<HashMap<String, Arc<Pending>>>);

pub fn read_selected(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let stat = path.symlink_metadata()?;
    if !stat.is_file()
        || stat.is_symlink()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        || path.ancestors().any(|p| p.is_symlink())
    {
        return Err(err("unsafe_path"));
    }
    if stat.len() > limit as u64 {
        return Err(err("file_too_large"));
    }
    let mut file = std::fs::File::open(path)?.take(limit as u64 + 1);
    let mut data = Vec::with_capacity(stat.len() as usize);
    file.read_to_end(&mut data)?;
    if data.len() > limit {
        return Err(err("file_too_large"));
    }
    Ok(data)
}
pub fn decode_import(opts: &ImportOptions, bytes: &[u8], at: Time) -> Result<Parsed> {
    decode_with(opts, bytes, at, extract_pdf)
}
fn decode_with(
    opts: &ImportOptions,
    bytes: &[u8],
    at: Time,
    pdf: fn(&[u8]) -> Result<Extracted>,
) -> Result<Parsed> {
    if bytes.len() > MAX_DOWNLOAD {
        return Err(err("file_too_large"));
    }
    let mut parsed = match opts.format.as_str() {
        "stream" => {
            #[derive(Deserialize)]
            struct Stream {
                advisory_id: String,
                product: String,
                events: Vec<Value>,
            }
            let input: Stream = serde_json::from_slice(bytes)?;
            let batch=parse_stream(&json!({"advisory_id":input.advisory_id,"product":input.product,"events":input.events})).map_err(err)?;
            Parsed {
                batch,
                issues: vec![],
            }
        }
        "paper_pdf" | "paper_id" | "bibliography" | "paper_json" => {
            parse_papers(opts, bytes, at, pdf)?
        }
        "osv_zip" => osv_archive(bytes, at)?,
        format if inventory_format(format) => parse_inventory(opts, bytes, at)?,
        other => parse_feed(other, bytes, at)?,
    };
    for a in &mut parsed.batch.articles {
        a.public = opts.allow_analysis
            && (a.kind != argus_domain::Kind::Paper
                || opts.format == "arxiv"
                || opts.paper.retain_text);
        a.redistributable = opts.allow_exchange;
        if a.observed_at > at {
            return Err(err("future_evidence"));
        }
    }
    Ok(parsed)
}
impl Previews {
    pub fn preview(
        &self,
        store: &Store,
        opts: &ImportOptions,
        path: Option<PathBuf>,
        at: Time,
    ) -> Result<Preview> {
        self.preview_with(store, opts, path, at, isolated_pdf)
    }
    pub fn preview_with(
        &self,
        store: &Store,
        opts: &ImportOptions,
        path: Option<PathBuf>,
        at: Time,
        pdf: fn(&[u8]) -> Result<Extracted>,
    ) -> Result<Preview> {
        if opts.format == "paper_pdf" && path.is_none() {
            return Err(err("file_required"));
        }
        let bytes = if let Some(path) = &path {
            let suffix = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let valid = match opts.format.as_str() {
                "rss" | "atom" | "arxiv" => matches!(suffix.as_str(), "rss" | "atom" | "xml"),
                "bibliography" => suffix == "bib",
                "paper_pdf" => suffix == "pdf",
                "paper_id" => suffix == "txt",
                "device_csv" => suffix == "csv",
                "osv_zip" => suffix == "zip",
                "cargo_lock" | "uv_lock" => suffix == "lock",
                "epss" => matches!(suffix.as_str(), "csv" | "json"),
                _ => suffix == "json",
            };
            if !valid {
                return Err(err("extension_mismatch"));
            }
            read_selected(path, MAX_DOWNLOAD)?
        } else {
            opts.input
                .as_ref()
                .ok_or_else(|| err("missing_input"))?
                .as_bytes()
                .to_vec()
        };
        let parsed = decode_with(opts, &bytes, at, pdf)?;
        let Batch {
            articles,
            components,
        } = &parsed.batch;
        let mut duplicates = parsed
            .issues
            .iter()
            .filter(|r| r.code == "duplicate_component")
            .count();
        let mut seen = std::collections::HashSet::new();
        let mut check = store
            .db
            .prepare("SELECT 1 FROM revision WHERE document=? AND digest=?")?;
        for a in articles {
            let key = (a.document(), a.content_hash());
            if !seen.insert(key.clone()) || check.exists(params![key.0, key.1])? {
                duplicates += 1;
            }
        }
        let mut check = store
            .db
            .prepare("SELECT 1 FROM component WHERE snapshot=? AND component_key=?")?;
        for c in components {
            if check.exists(params![c.snapshot, c.key()])? {
                duplicates += 1;
            }
        }
        let id = Uuid::new_v4().to_string();
        let result = Preview {
            id: id.clone(),
            hash: hash(&bytes),
            articles: articles.len(),
            components: components.len(),
            unknown: components
                .iter()
                .filter(|c| c.version.as_deref().is_none_or(|v| v.is_empty()))
                .count(),
            duplicates,
            issues: parsed.issues.clone(),
            coverage: components
                .iter()
                .map(|c| c.coverage.clone())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            sample: json!({"articles":articles.iter().take(3).map(|a|json!({"id":a.external_id,"title":a.title,"product":a.product,"warnings":a.meta["warnings"],"pages":a.meta["pages"].as_array().map(Vec::len),"allowed":a.public,"share":a.redistributable})).collect::<Vec<_>>(),
                          "components":components.iter().take(5).collect::<Vec<_>>()}),
        };
        let mut cache = self.0.lock().map_err(|_| err("busy"))?;
        cache.retain(|_, p| Arc::strong_count(p) > 1 || p.created.elapsed().as_secs() < 900);
        if cache.len() >= 8
            && let Some(old) = cache
                .iter()
                .filter(|(_, p)| Arc::strong_count(p) == 1)
                .min_by_key(|(_, p)| p.created)
                .map(|(k, _)| k.clone())
        {
            cache.remove(&old);
        }
        if cache.len() >= 8 {
            return Err(err("busy"));
        }
        cache.insert(
            id,
            Arc::new(Pending {
                job: ImportJob::default(),
                workspace: store.id()?,
                source: opts.format.clone(),
                created: Instant::now(),
                hash: result.hash.clone(),
                parsed,
                path,
            }),
        );
        Ok(result)
    }
    pub fn commit(
        &self,
        store: &mut Store,
        request: &str,
        id: &str,
        fingerprint: &str,
        at: Time,
    ) -> Result<Stats> {
        let p = self.get(&store.id()?, id)?;
        if p.hash != fingerprint {
            return Err(err("expired_preview"));
        }
        p.job.run(request, || {
            let mut pdf = None;
            if let Some(path) = &p.path {
                let bytes = read_selected(path, MAX_DOWNLOAD)?;
                if hash(&bytes) != fingerprint {
                    return Err(err("file_changed"));
                }
                if p.source == "paper_pdf" {
                    pdf = Some(bytes);
                }
            }
            if p.parsed.batch.articles.is_empty() && p.parsed.batch.components.is_empty() {
                return Err(err("empty_preview"));
            }
            store.accept(
                request,
                &p.parsed.batch,
                Run {
                    source: &p.source,
                    raw_hash: fingerprint,
                    issues: &p.parsed.issues,
                    job: Some(&p.job),
                    pdf: pdf.as_deref(),
                    ..Run::default()
                },
                at,
            )
        })
    }
    fn get(&self, workspace: &str, id: &str) -> Result<Arc<Pending>> {
        let cache = self.0.lock().map_err(|_| err("busy"))?;
        let p = cache.get(id).ok_or_else(|| err("expired_preview"))?;
        if p.workspace != workspace
            || (p.created.elapsed().as_secs() >= 900 && !p.job.status()?.running())
        {
            return Err(err("expired_preview"));
        }
        Ok(Arc::clone(p))
    }
    pub fn status(&self, workspace: &str, id: &str) -> Result<ImportProgress> {
        self.get(workspace, id)?.job.status()
    }
    pub fn cancel(&self, workspace: &str, id: &str, attempt: &str) -> Result<bool> {
        let p = self.get(workspace, id)?;
        if p.source == "paper_pdf" {
            return Ok(false);
        }
        p.job.cancel(attempt)
    }
    pub fn clear(&self, workspace: &str) {
        if let Ok(mut cache) = self.0.lock() {
            cache.retain(|_, p| p.workspace != workspace)
        }
    }
}
pub fn issues_csv(issues: &[Issue]) -> Result<Vec<u8>> {
    let mut writer = csv::Writer::from_writer(vec![0xef, 0xbb, 0xbf]);
    writer
        .write_record(["row", "issue"])
        .map_err(|_| err("io"))?;
    for row in issues {
        let mut code = row.code.clone();
        if code.trim_start().starts_with(['+', '-', '@', '='])
            || code.starts_with(['\t', '\r', '\n'])
        {
            code.insert(0, '\'');
        }
        writer
            .write_record([row.row.to_string(), code])
            .map_err(|_| err("io"))?;
    }
    writer.into_inner().map_err(|_| err("io"))
}
pub fn atomic_new(file: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    atomic_with(file, bytes, |f, data| Ok(f.write_all(data)?))
}
fn atomic_with(
    file: &Path,
    bytes: &[u8],
    write: impl FnOnce(&mut std::fs::File, &[u8]) -> Result<()>,
) -> Result<()> {
    let dir = file.parent().ok_or_else(|| err("unsafe_path"))?;
    checked_dir(dir)?;
    if file.exists() || file.is_symlink() {
        return Err(err("file_exists"));
    }
    let mut tmp = tempfile::Builder::new()
        .prefix(".argus-")
        .tempfile_in(dir)?;
    write(tmp.as_file_mut(), bytes)?;
    tmp.as_file().sync_all()?;
    if hash(read_selected(tmp.path(), bytes.len())?) != hash(bytes) {
        return Err(err("write_failed"));
    }
    tmp.persist_noclobber(file)
        .map_err(|e| Error::from(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn interrupted_temp_cleanup_and_out_of_space() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("new.pdf");
        let old = dir.path().join("previous.pdf");
        let bytes = vec![73; 8192];
        atomic_new(&old, b"old intact").unwrap();
        for (code, expected) in [
            (std::io::ErrorKind::StorageFull, "disk_full"),
            (std::io::ErrorKind::Interrupted, "interrupted"),
        ] {
            let error = atomic_with(&file, &bytes, |f, data| {
                f.write_all(&data[..2048])?;
                Err(std::io::Error::from(code).into())
            })
            .unwrap_err();
            assert_eq!(error.code, expected);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
            assert_eq!(std::fs::read(&old).unwrap(), b"old intact");
        }
        assert_eq!(
            atomic_with(&file, &bytes, |f, data| Ok(f.write_all(&data[..16])?))
                .unwrap_err()
                .code,
            "write_failed"
        );
        assert!(!file.exists());
        atomic_new(&file, &bytes).unwrap();
        assert_eq!(std::fs::read(file).unwrap(), bytes);
    }
}
