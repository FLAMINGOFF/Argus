//! Paginated PDF output. Use an embedded, subset TrueType font and a Unicode
//! map so readers copy and search the same characters that were authored.
use crate::*;
use lopdf::{Document, Object, Stream, dictionary};
use std::{collections::BTreeMap, fmt::Write};
use subsetter::{GlyphRemapper, subset};
use ttf_parser::Face;
const FONT: &[u8] = include_bytes!("../assets/NotoSansSC-Regular.ttf");
const LEFT: f32 = 58.;
const WIDTH: f32 = 496.;
const TOP: f32 = 713.;
const BASE: f32 = 66.;
const NAME: &str = "ARGUSS+ArgusSansSC-Regular";

struct Metrics<'a> {
    face: Face<'a>,
    glyphs: GlyphRemapper,
    ids: BTreeMap<char, u16>,
    widths: Vec<i64>,
    cid_map: Vec<u8>,
}
impl Metrics<'_> {
    fn create(doc: &Publication) -> Result<Self> {
        let face = Face::parse(FONT, 0).map_err(|_| err("font_failed"))?;
        let mut m = Self {
            face,
            glyphs: GlyphRemapper::new(),
            ids: BTreeMap::new(),
            widths: vec![],
            cid_map: vec![0, 0],
        };
        for value in std::iter::once("ARGUS  /  0123456789")
            .chain(doc.blocks.iter().map(|b| b.text.as_str()))
        {
            for c in value.chars() {
                if m.ids.contains_key(&c) {
                    continue;
                }
                let gid = m
                    .face
                    .glyph_index(c)
                    .or_else(|| m.face.glyph_index('□'))
                    .ok_or_else(|| err("missing_glyph"))?;
                let w = m
                    .face
                    .glyph_hor_advance(gid)
                    .unwrap_or(m.face.units_per_em()) as f32;
                m.widths
                    .push((w * 1000. / m.face.units_per_em() as f32).round() as i64);
                m.cid_map.extend(m.glyphs.remap(gid.0).to_be_bytes());
                let cid = u16::try_from(m.widths.len()).map_err(|_| err("font_limit"))?;
                m.ids.insert(c, cid);
            }
        }
        Ok(m)
    }
    fn width(&self, c: char, size: f32) -> f32 {
        self.widths[self.ids[&c] as usize - 1] as f32 * size / 1000.
    }
    fn encode(&self, text: &str) -> String {
        let mut s = String::new();
        for c in text.chars() {
            let _ = write!(s, "{:04X}", self.ids[&c]);
        }
        s
    }
    fn embed(&self, pdf: &mut Document) -> Result<lopdf::ObjectId> {
        let font = subset(FONT, 0, &self.glyphs).map_err(|_| err("font_failed"))?;
        let file = pdf.add_object(Stream::new(dictionary! {"Length1"=>font.len()as i64}, font));
        let descriptor=pdf.add_object(dictionary!{"Type"=>"FontDescriptor","FontName"=>NAME,
            "Flags"=>4,"FontBBox"=>vec![(-1002).into(),(-1048).into(),2928.into(),1808.into()],
            "ItalicAngle"=>0,"Ascent"=>880,"Descent"=>-120,"CapHeight"=>735,"StemV"=>80,"FontFile2"=>file});
        let map = pdf.add_object(Stream::new(dictionary! {}, self.cid_map.clone()));
        let widths = Object::Array(self.widths.iter().copied().map(Object::Integer).collect());
        let ids = dictionary! {"Registry"=>Object::string_literal("Adobe"),"Ordering"=>Object::string_literal("Identity"),"Supplement"=>0};
        let desc=pdf.add_object(dictionary!{"Type"=>"Font","Subtype"=>"CIDFontType2","BaseFont"=>NAME,
            "CIDSystemInfo"=>ids,"DW"=>1000,"W"=>vec![1.into(),widths],"FontDescriptor"=>descriptor,"CIDToGIDMap"=>map});
        let mut cmap = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        for group in self.ids.iter().collect::<Vec<_>>().chunks(80) {
            let _ = writeln!(cmap, "{} beginbfchar", group.len());
            for (c, cid) in group {
                let mut target = String::new();
                for unit in c.encode_utf16(&mut [0; 2]) {
                    let _ = write!(target, "{unit:04X}");
                }
                let _ = writeln!(cmap, "<{cid:04X}> <{target}>");
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        let unicode = pdf.add_object(Stream::new(dictionary! {}, cmap.into_bytes()));
        Ok(pdf.add_object(
            dictionary! {"Type"=>"Font","Subtype"=>"Type0","BaseFont"=>NAME,
            "Encoding"=>"Identity-H","DescendantFonts"=>vec![desc.into()],"ToUnicode"=>unicode},
        ))
    }
    fn wrap(&self, s: &str, size: f32) -> Vec<String> {
        let text: Vec<char> = s.chars().collect();
        let mut lines = vec![];
        let mut start = 0;
        while start < text.len() {
            let (mut end, mut stop, mut width) = (start, start, 0.);
            while end < text.len() {
                let c = text[end];
                width += self.width(c, size);
                if width > WIDTH {
                    break;
                }
                end += 1;
                if (c.is_whitespace() || c as u32 > 0x2e80 || "/-.,;".contains(c))
                    && !text
                        .get(end)
                        .is_some_and(|c| "。；，、！：？)]】）》”’".contains(*c))
                {
                    stop = end
                }
            }
            if end < text.len() && stop > start + (end - start) / 2 {
                end = stop
            }
            end = end.max(start + 1);
            lines.push(
                text[start..end]
                    .iter()
                    .collect::<String>()
                    .trim_end()
                    .into(),
            );
            start = end;
            while start < text.len() && text[start].is_whitespace() {
                start += 1;
            }
        }
        lines
    }
}
struct Line<'a> {
    y: f32,
    text: String,
    style: Style,
    link: Option<&'a str>,
}
fn sizing(style: Style) -> (f32, f32, f32, f32) {
    match style {
        Style::Title => (22., 32., 0., 6.),
        Style::Heading => (14., 22., 12., 3.),
        Style::Body => (11., 17., 0., 5.),
        Style::Caption | Style::Link => (9.5, 15., 0., 4.),
    }
}
fn layout<'a>(p: &'a Publication, m: &Metrics) -> Result<Vec<Vec<Line<'a>>>> {
    let mut pages = vec![];
    let mut page = vec![];
    let mut y = TOP;
    for (index, b) in p.blocks.iter().enumerate() {
        let (size, leading, before, after) = sizing(b.style);
        let lines = m.wrap(&b.text, size);
        let next = p.blocks.get(index + 1).map(|b| b.style);
        let reserve = match (b.style, next) {
            (Style::Title | Style::Heading, _) => {
                let follow = p
                    .blocks
                    .get(index + 1)
                    .map(|b| {
                        let (sz, step, _, _) = sizing(b.style);
                        let paired = b.style == Style::Body
                            && p.blocks
                                .get(index + 2)
                                .is_some_and(|c| c.style == Style::Caption);
                        let (limit, extra) = if paired { (7, 45.) } else { (2, 0.) };
                        step * m.wrap(&b.text, sz).len().min(limit) as f32 + extra
                    })
                    .unwrap_or(0.);
                leading * lines.len().min(6) as f32 + after + follow
            }
            (Style::Body, Some(Style::Caption)) => leading * lines.len().min(7) as f32 + 45.,
            (Style::Caption, Some(Style::Link)) => 34.,
            _ => leading * lines.len().min(2) as f32,
        };
        if !page.is_empty() && y - before - reserve < BASE {
            pages.push(std::mem::take(&mut page));
            y = TOP;
        }
        if !page.is_empty() {
            y -= before
        }
        let count = lines.len();
        for (n, text) in lines.into_iter().enumerate() {
            if !page.is_empty()
                && (y < BASE + size || (n > 0 && n + 2 == count && y < BASE + size + leading))
            {
                pages.push(std::mem::take(&mut page));
                y = TOP;
            }
            if pages.len() > 1500 {
                return Err(err("export_size"));
            }
            page.push(Line {
                y: y - size,
                text,
                style: b.style,
                link: (b.style == Style::Link).then_some(&b.text),
            });
            y -= leading;
        }
        y -= after;
    }
    if !page.is_empty() {
        pages.push(page)
    }
    Ok(pages)
}

pub fn render(publication: &Publication) -> Result<Vec<u8>> {
    let m = Metrics::create(publication)?;
    let pages = layout(publication, &m)?;
    let mut pdf = Document::with_version("1.7");
    let font = m.embed(&mut pdf)?;
    let resources = pdf.add_object(dictionary! {"Font"=>dictionary!{"F1"=>font}});
    let parent = pdf.new_object_id();
    let mut kids = vec![];
    let count = pages.len();
    for (n, page) in pages.into_iter().enumerate() {
        let mut content = String::from(
            "0.004 0.43 0.40 rg 58 750 17 4 re f\n0.72 0.80 0.80 RG 0.55 w 58 733 m 554 733 l S 58 51 m 554 51 l S\n",
        );
        let _ = writeln!(
            content,
            "BT /F1 10 Tf 82 748 Td <{}> Tj ET",
            m.encode("ARGUS")
        );
        let footer = format!("{}  /  {count}", n + 1);
        let x = 554. - footer.chars().map(|c| m.width(c, 9.)).sum::<f32>();
        let _ = writeln!(
            content,
            "0.26 0.34 0.39 rg BT /F1 9 Tf {x:.2} 32 Td <{}> Tj ET",
            m.encode(&footer)
        );
        let mut annots = vec![];
        for line in page {
            let size = sizing(line.style).0;
            let color = match line.style {
                Style::Heading | Style::Link => "0.01 0.36 0.34",
                Style::Title => "0.06 0.17 0.22",
                Style::Body => "0.08 0.12 0.15",
                Style::Caption => "0.26 0.34 0.39",
            };
            let y = line.y;
            let _ = writeln!(
                content,
                "{color} rg BT /F1 {size} Tf {LEFT} {y:.2} Td <{}> Tj ET",
                m.encode(&line.text)
            );
            if let Some(url) = line.link {
                let right = LEFT + line.text.chars().map(|c| m.width(c, size)).sum::<f32>();
                let annotation=pdf.add_object(dictionary!{"Type"=>"Annot","Subtype"=>"Link",
                   "Rect"=>vec![LEFT.into(),(y-2.).into(),right.into(),(y+size).into()],
                   "Border"=>vec![0.into(),0.into(),0.into()],"A"=>dictionary!{"S"=>"URI","URI"=>Object::string_literal(url)}});
                annots.push(annotation.into())
            }
        }
        let stream = pdf.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        kids.push(
            pdf.add_object(dictionary! {
                "Type"=>"Page","Parent"=>parent,"Contents"=>stream,"Resources"=>resources,
                "MediaBox"=>vec![0.into(),0.into(),612.into(),792.into()],"Annots"=>annots
            })
            .into(),
        );
    }
    pdf.objects.insert(
        parent,
        dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>count as i64}.into(),
    );
    let catalog = pdf.add_object(dictionary! {"Type"=>"Catalog","Pages"=>parent});
    pdf.trailer.set("Root", catalog);
    pdf.compress();
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes)?;
    let check = Document::load_mem(&bytes).map_err(|_| err("pdf_failed"))?;
    if check.get_pages().len() != count {
        return Err(err("pdf_failed"));
    }
    Ok(bytes)
}
