//! An editable, macro-free Word document. No images, templates or automatic
//! external resources. Only pre-validated HTTPS citations can be activated.
use crate::*;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

fn xml(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
const TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>
</Types>"#;
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const STYLES: &str = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Microsoft YaHei" w:cs="Arial"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="en-US" w:eastAsia="zh-CN"/></w:rPr></w:rPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal">
<w:name w:val="Normal"/><w:qFormat/><w:pPr><w:widowControl/><w:wordWrap w:val="1"/><w:spacing w:after="130" w:line="310" w:lineRule="auto"/></w:pPr>
<w:rPr><w:color w:val="141C21"/><w:sz w:val="22"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Title">
<w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Caption"/><w:qFormat/>
<w:pPr><w:keepNext/><w:keepLines/><w:spacing w:after="140" w:line="290" w:lineRule="auto"/></w:pPr>
<w:rPr><w:b/><w:color w:val="112D38"/><w:sz w:val="44"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1">
<w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/>
<w:pPr><w:keepNext/><w:spacing w:before="270" w:after="100" w:line="295" w:lineRule="auto"/><w:outlineLvl w:val="0"/></w:pPr>
<w:rPr><w:b/><w:color w:val="124D50"/><w:sz w:val="28"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Caption">
<w:name w:val="caption"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="130"/></w:pPr>
<w:rPr><w:color w:val="425A64"/><w:sz w:val="19"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="056564"/><w:u w:val="single"/></w:rPr></w:style>
</w:styles>"#;

pub fn render(doc: &Publication) -> Result<Vec<u8>> {
    let mut data = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |file: &str, content: &str| -> Result<()> {
        // Fail closed on unrepresentable text before any final file exists.
        roxmltree::Document::parse(content).map_err(|_| err("document_xml"))?;
        data.start_file(
            file,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
        )
        .map_err(|_| err("docx_failed"))?;
        data.write_all(b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n")?;
        data.write_all(content.as_bytes())?;
        Ok(())
    };
    add("[Content_Types].xml", TYPES)?;
    add(
        "_rels/.rels",
        &format!(
            r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="root" Type="{OFFICE}/officeDocument" Target="word/document.xml"/></Relationships>"#
        ),
    )?;
    add("word/styles.xml", STYLES)?;
    add(
        "word/footer1.xml",
        &format!(
            r#"<w:ftr xmlns:w="{WORD}"><w:p><w:pPr><w:pStyle w:val="Caption"/><w:pBdr><w:top w:val="single" w:sz="5" w:space="8" w:color="B6CCCB"/></w:pBdr><w:tabs><w:tab w:val="right" w:pos="9360"/></w:tabs></w:pPr><w:r><w:t>ARGUS</w:t><w:tab/></w:r><w:fldSimple w:instr="PAGE"><w:r><w:t>1</w:t></w:r></w:fldSimple><w:r><w:t xml:space="preserve"> / </w:t></w:r><w:fldSimple w:instr="NUMPAGES"><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:ftr>"#
        ),
    )?;
    let mut rels = format!(
        r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="styles" Type="{OFFICE}/styles" Target="styles.xml"/><Relationship Id="footer" Type="{OFFICE}/footer" Target="footer1.xml"/>"#
    );
    let mut body = format!(r#"<w:document xmlns:w="{WORD}" xmlns:r="{OFFICE}"><w:body>"#);
    for (i, block) in doc.blocks.iter().enumerate() {
        let style = match block.style {
            Style::Title => "Title",
            Style::Heading => "Heading1",
            Style::Body => "Normal",
            _ => "Caption",
        };
        let next = doc.blocks.get(i + 1).map(|v| v.style);
        let keep = if matches!(
            (block.style, next),
            (Style::Body, Some(Style::Caption)) | (Style::Caption, Some(Style::Link))
        ) {
            "<w:keepNext/>"
        } else {
            ""
        };
        let text = xml(&block.text);
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>{keep}</w:pPr>"#
        ));
        if block.style == Style::Link {
            rels.push_str(&format!(r#"<Relationship Id="link{i}" Type="{OFFICE}/hyperlink" Target="{text}" TargetMode="External"/>"#));
            body.push_str(&format!(r#"<w:hyperlink r:id="link{i}"><w:r><w:rPr><w:rStyle w:val="Hyperlink"/></w:rPr><w:t>{text}</w:t></w:r></w:hyperlink>"#));
        } else {
            body.push_str(&format!(
                r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#
            ));
        }
        body.push_str("</w:p>");
    }
    body.push_str(r#"<w:sectPr><w:footerReference w:type="default" r:id="footer"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1296" w:right="1440" w:bottom="1440" w:left="1440" w:header="650" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#);
    rels.push_str("</Relationships>");
    add("word/_rels/document.xml.rels", &rels)?;
    add("word/document.xml", &body)?;
    let bytes = data.finish().map_err(|_| err("docx_failed"))?.into_inner();
    let mut check =
        zip::ZipArchive::new(Cursor::new(bytes.as_slice())).map_err(|_| err("docx_failed"))?;
    check
        .by_name("word/document.xml")
        .map_err(|_| err("docx_failed"))?;
    Ok(bytes)
}
