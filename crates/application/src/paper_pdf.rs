//! Text extraction only. No rendering engine, hyperlinks, attachments,
//! external resources, JavaScript, fonts or actions are executed.
use crate::*;
use lopdf::{Document, Encoding, Object, content::Content};
use regex::Regex;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    sync::LazyLock,
};
const MAX_TEXT: usize = 2_000_000;
const MAX_CONTENT: usize = 12_000_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PhysicalPage {
    pub physical: u32,
    pub printed: Option<String>,
    pub text: String,
    pub layout: String,
    pub warnings: Vec<String>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Extracted {
    pub pages: Vec<PhysicalPage>,
    pub warnings: Vec<String>,
    pub digest: String,
}
#[derive(Debug, Clone)]
struct Fragment {
    x: f32,
    y: f32,
    text: String,
}
fn decode(out: &mut String, encoding: &Encoding, items: &[Object], depth: usize) -> Result<()> {
    if depth > 3 {
        return Err(err("pdf_structure"));
    }
    for item in items {
        match item {
            Object::String(b, _) => {
                out.push_str(&Document::decode_text(encoding, b).map_err(|_| err("pdf_encoding"))?)
            }
            Object::Array(v) => decode(out, encoding, v, depth + 1)?,
            Object::Integer(n) if *n < -130 => out.push(' '),
            Object::Real(n) if *n < -130.0 => out.push(' '),
            _ => {}
        }
        if out.len() > MAX_TEXT {
            return Err(err("pdf_too_large"));
        }
    }
    Ok(())
}
fn text_stream(doc: &Document, id: lopdf::ObjectId) -> Result<Vec<u8>> {
    let mut result = vec![];
    for oid in doc.get_page_contents(id) {
        let stream = doc
            .get_object(oid)
            .and_then(|v| v.as_stream())
            .map_err(|_| err("pdf_structure"))?;
        let cap = MAX_CONTENT.saturating_sub(result.len());
        let mut bytes = stream.content.clone();
        if stream.dict.has(b"Filter") {
            let filters = stream.filters().map_err(|_| err("pdf_encoding"))?;
            if filters.len() > 3 {
                return Err(err("pdf_encoding"));
            }
            for filter in filters {
                match filter {
                    b"FlateDecode" | b"Fl" => {
                        let mut buf = vec![];
                        flate2::read::ZlibDecoder::new(&bytes[..])
                            .take(cap as u64 + 1)
                            .read_to_end(&mut buf)
                            .map_err(|_| err("pdf_encoding"))?;
                        bytes = buf;
                    }
                    b"ASCII85Decode" | b"A85" => bytes = ascii85(&bytes)?,
                    _ => return Err(err("pdf_encoding")),
                }
                if bytes.len() > cap {
                    return Err(err("pdf_too_large"));
                }
            }
        }
        if bytes.len() > cap {
            return Err(err("pdf_too_large"));
        }
        result.append(&mut bytes);
        result.push(b'\n');
    }
    Ok(result)
}
fn ascii85(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut group = [84u8; 5];
    let mut n = 0;
    let word = |v: &[u8]| {
        v.iter()
            .try_fold(0u32, |x, c| x.checked_mul(85)?.checked_add(*c as u32))
            .map(u32::to_be_bytes)
            .ok_or_else(|| err("pdf_encoding"))
    };
    for &b in data {
        match b {
            b'~' => break,
            b'z' if n == 0 => out.extend([0; 4]),
            b'!'..=b'u' => {
                group[n] = b - 33;
                n += 1;
                if n == 5 {
                    out.extend(word(&group)?);
                    group = [84; 5];
                    n = 0;
                }
            }
            _ if b.is_ascii_whitespace() => {}
            _ => return Err(err("pdf_encoding")),
        }
        if out.len() > MAX_CONTENT {
            return Err(err("pdf_too_large"));
        }
    }
    if n == 1 {
        return Err(err("pdf_encoding"));
    }
    if n > 1 {
        out.extend_from_slice(&word(&group)?[..n - 1]);
    }
    Ok(out)
}

fn lines(doc: &Document, id: lopdf::ObjectId, physical: u32) -> Result<PhysicalPage> {
    let mut result = PhysicalPage {
        physical,
        ..Default::default()
    };
    let fonts = doc
        .get_page_fonts(id)
        .map_err(|_| err("pdf_encoding"))?
        .into_iter()
        .filter_map(|(name, font)| font.get_font_encoding(doc).ok().map(|e| (name, e)))
        .collect::<BTreeMap<_, _>>();
    let content = Content::decode(&text_stream(doc, id)?).map_err(|_| err("pdf_structure"))?;
    if content.operations.len() > 200_000 {
        return Err(err("pdf_too_large"));
    }
    let mut encoding = None;
    let (mut x, mut y, mut leading) = (0f32, 0f32, 12.0f32);
    let mut blocks = Vec::<Fragment>::new();
    let mut total = 0;
    let mut unsupported = false;
    let mut shift = (0.0f32, 0.0f32);
    let mut stack = Vec::new();
    for op in &content.operations {
        let get = |i: usize| {
            op.operands
                .get(i)
                .and_then(|v| v.as_float().ok())
                .unwrap_or_default()
        };
        match op.operator.as_str() {
            "q" => stack.push(shift),
            "Q" => shift = stack.pop().unwrap_or_default(),
            "cm" => {
                if get(1) != 0. || get(2) != 0. {
                    unsupported = true;
                }
                shift.0 += get(4);
                shift.1 += get(5);
            }
            "BT" => {
                x = 0.;
                y = 0.;
            }
            "Tm" => {
                x = get(4);
                y = get(5);
                if get(1) != 0. || get(2) != 0. {
                    unsupported = true;
                }
            }
            "Td" | "TD" => {
                x += get(0);
                y += get(1);
                if op.operator == "TD" {
                    leading = -get(1)
                }
            }
            "T*" => y -= leading,
            "TL" => leading = get(0),
            "Tf" => {
                encoding = op
                    .operands
                    .first()
                    .and_then(|a| a.as_name().ok())
                    .and_then(|name| fonts.get(name));
            }
            "Tj" | "TJ" | "'" | "\"" => {
                if matches!(op.operator.as_str(), "'" | "\"") {
                    y -= leading
                }
                let Some(font) = encoding else {
                    unsupported = true;
                    continue;
                };
                let mut text = String::new();
                if decode(&mut text, font, &op.operands, 0).is_err() {
                    unsupported = true;
                    continue;
                }
                total += text.len();
                if total > MAX_TEXT {
                    return Err(err("pdf_too_large"));
                }
                if text.trim().is_empty() {
                    continue;
                }
                let (left, down) = (x + shift.0, y + shift.1);
                if let Some(prev) = blocks.last_mut()
                    && (prev.y - down).abs() < 1.2
                    && (prev.x - left).abs() < 160.
                {
                    if (prev.x - left).abs() > 2.0 {
                        prev.text.push(' ')
                    }
                    prev.text.push_str(&text);
                    continue;
                }
                blocks.push(Fragment {
                    x: left,
                    y: down,
                    text,
                });
            }
            _ => {}
        }
    }
    if unsupported {
        result.warnings.push("check_reading_order".into());
    }
    if blocks.is_empty() {
        result.warnings.push("no_text".into());
        result.layout = "unknown".into();
        return Ok(result);
    }
    static PAGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*[-—]?\s*(?:page\s+|第\s*)?(\d{1,5}|[ivxlcdm]{1,9})(?:\s*页|\s+of\s+\d+)?\s*[-—]?\s*$").unwrap()
    });
    let bottom = blocks
        .iter()
        .map(|p| p.y)
        .reduce(f32::min)
        .unwrap_or_default();
    if let Some(c) = blocks
        .iter()
        .filter(|p| p.y == bottom && p.y <= 100.)
        .find_map(|p| PAGE.captures(&p.text))
    {
        result.printed = Some(c[1].to_owned());
    }
    let left = blocks
        .iter()
        .filter(|p| p.text.trim().len() > 3 && p.y > 60.)
        .map(|p| p.x)
        .reduce(f32::min)
        .unwrap_or_default();
    let split = left + 165.;
    let (mut a, mut b): (Vec<_>, Vec<_>) = blocks
        .iter()
        .filter(|p| p.y > 60.)
        .partition(|p| p.x < split);
    let columns = a.len() >= 2
        && b.len() >= 2
        && a.iter()
            .filter(|p| b.iter().any(|q| (q.y - p.y).abs() < 14.))
            .count()
            >= 2;
    if columns {
        result.layout = "two_columns".into();
        result.warnings.push("check_columns".into());
        for group in [&mut a, &mut b] {
            group.sort_by(|a, b| b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x)))
        }
        a.append(&mut b);
        a.extend(blocks.iter().filter(|p| p.y <= 60.));
    } else {
        result.layout = "linear".into();
        a = blocks.iter().collect();
    }
    result.text = a
        .into_iter()
        .map(|p| p.text.trim().replace('\0', ""))
        .collect::<Vec<_>>()
        .join("\n");
    if result.text.contains('\u{fffd}') {
        result.warnings.push("check_encoding".into())
    }
    Ok(result)
}

pub fn extract_pdf(bytes: &[u8]) -> Result<Extracted> {
    if !bytes.starts_with(b"%PDF-") || bytes.len() > MAX_DOWNLOAD {
        return Err(err("invalid_pdf"));
    }
    let doc = Document::load_mem(bytes).map_err(|_| err("invalid_pdf"))?;
    if doc.is_encrypted() {
        return Err(err("encrypted_pdf"));
    }
    let pages = doc.get_pages();
    if pages.is_empty() || pages.len() > 500 || doc.objects.len() > 200_000 {
        return Err(err("pdf_too_large"));
    }
    let mut out = Extracted {
        digest: hash(bytes),
        ..Default::default()
    };
    let mut length = 0;
    for (physical, id) in pages {
        let page = match lines(&doc, id, physical) {
            Ok(page) => page,
            Err(e) if e.code != "pdf_too_large" => PhysicalPage {
                physical,
                layout: "unknown".into(),
                warnings: vec![e.code],
                ..Default::default()
            },
            Err(e) => return Err(e),
        };
        length += page.text.len();
        if length > MAX_TEXT {
            return Err(err("pdf_too_large"));
        }
        out.warnings.extend(page.warnings.iter().cloned());
        out.pages.push(page);
    }
    out.warnings.sort();
    out.warnings.dedup();
    Ok(out)
}

/// Called before initializing the native window. Only bytes arrive on stdin.
pub fn pdf_worker() {
    let parse = || -> Result<Extracted> {
        let mut data = vec![];
        std::io::stdin()
            .take(MAX_DOWNLOAD as u64 + 1)
            .read_to_end(&mut data)?;
        extract_pdf(&data)
    };
    let _ = serde_json::to_writer(std::io::stdout(), &parse());
}

pub fn isolated_pdf(data: &[u8]) -> Result<Extracted> {
    use std::{
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    if data.len() > MAX_DOWNLOAD {
        return Err(err("file_too_large"));
    }
    // Keep using the verified running image if a concurrent Linux build or
    // package update replaces its directory entry. current_exe() can point at
    // a deleted (or different) file while this process is still serving IPC.
    #[cfg(target_os = "linux")]
    let executable = "/proc/self/exe";
    #[cfg(not(target_os = "linux"))]
    let executable = std::env::current_exe()?;
    let mut child = Command::new(executable)
        .arg("--argus-pdf")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().ok_or_else(|| err("worker_failed"))?;
    let output = child.stdout.take().ok_or_else(|| err("worker_failed"))?;
    let bytes = data.to_vec();
    let writer = std::thread::spawn(move || input.write_all(&bytes));
    let reader = std::thread::spawn(move || {
        let mut response = vec![];
        output
            .take(14_000_001)
            .read_to_end(&mut response)
            .map(|_| response)
    });
    let start = Instant::now();
    let ok = loop {
        if let Some(exit) = child.try_wait()? {
            break exit.success();
        }
        if start.elapsed() > Duration::from_secs(25) {
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let _ = writer.join();
    let response = reader.join().map_err(|_| err("worker_failed"))??;
    if !ok || response.len() > 14_000_000 {
        return Err(err("worker_failed"));
    }
    let page = serde_json::from_slice::<Result<Extracted>>(&response)
        .map_err(|_| err("worker_failed"))??;
    if page.digest != hash(data) {
        return Err(err("worker_failed"));
    }
    Ok(page)
}
