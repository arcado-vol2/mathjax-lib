//! Writes `_sandbox/omml.docx` and `_sandbox/omml.pptx` with every formula of the comparison list.
//! Run with `cargo run --example omml --features omml`, then open the files in Word and PowerPoint.

use mathjax_lib::{OMML, OmmlHost, Package, Parser, Render};
use std::fs::File;
use std::io::Write;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[path = "common/formulas.rs"]
mod formulas;
use formulas::FORMULAS;

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
const FORMULAS_PER_SLIDE: usize = 4;

fn main() {
    let parser = Parser::new(&[Package::Ams]);
    let render = |host, size, tex: &str, inline| {
        let renderer = if inline { OMML::inline(host, size) } else { OMML::new(host, size) };
        let formula = parser.parse(tex).unwrap_or_else(|e| panic!("{tex}: {e}"));
        renderer.render(&formula).unwrap_or_else(|e| panic!("{tex}: {e:?}")).data
    };

    let mut body = String::new();
    for (i, (tex, inline)) in FORMULAS.iter().enumerate() {
        let math = render(OmmlHost::Word, 14.0, tex, *inline);
        let before = if *inline { "<w:r><w:t xml:space=\"preserve\">Inline: </w:t></w:r>" } else { "" };
        body += &format!(
            "<w:p><w:pPr><w:keepNext/></w:pPr><w:r><w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/><w:sz w:val=\"16\"/></w:rPr><w:t>{}. {}</w:t></w:r></w:p><w:p>{before}{math}</w:p>",
            i + 1,
            escape(tex)
        );
    }
    let document = format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>");
    let main = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
    save(
        "omml.docx",
        vec![
            ("[Content_Types].xml".into(), content_types(&[("/word/document.xml".into(), main)])),
            ("_rels/.rels".into(), relationships(&[("officeDocument", "word/document.xml".into())])),
            ("word/document.xml".into(), document),
        ],
    );

    const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
    const GROUP: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>";
    let part = |name: &str| format!("application/vnd.openxmlformats-officedocument.{name}+xml");
    let (presentation, master, layout, slide, theme) = (
        part("presentationml.presentation.main"),
        part("presentationml.slideMaster"),
        part("presentationml.slideLayout"),
        part("presentationml.slide"),
        part("theme"),
    );
    let mut types = vec![
        ("/ppt/presentation.xml".to_string(), presentation.as_str()),
        ("/ppt/slideMasters/slideMaster1.xml".to_string(), &master),
        ("/ppt/slideLayouts/slideLayout1.xml".to_string(), &layout),
        ("/ppt/theme/theme1.xml".to_string(), &theme),
    ];
    let mut links = vec![("slideMaster", "slideMasters/slideMaster1.xml".to_string())];
    let mut files = Vec::new();
    let mut ids = String::new();
    for (s, chunk) in FORMULAS.chunks(FORMULAS_PER_SLIDE).enumerate() {
        let mut shapes = String::new();
        for (i, (tex, inline)) in chunk.iter().enumerate() {
            let math = render(OmmlHost::PowerPoint, 20.0, tex, *inline);
            let before = if *inline { "<a:r><a:rPr lang=\"en-US\" sz=\"2000\"/><a:t>Inline: </a:t></a:r>" } else { "" };
            let shape = |id: usize, y: usize, text: &str| {
                format!(
                    "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Text {id}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"300000\" y=\"{y}\"/><a:ext cx=\"8500000\" cy=\"300000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr wrap=\"square\"/><a:p>{text}</a:p></p:txBody></p:sp>"
                )
            };
            let (id, y) = (2 * i + 2, 150_000 + i * 1_650_000);
            let label = format!("<a:r><a:rPr lang=\"en-US\" sz=\"1000\"/><a:t>{}. {}</a:t></a:r>", s * FORMULAS_PER_SLIDE + i + 1, escape(tex));
            shapes += &format!(
                "{}<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\">{}</mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent>",
                shape(id, y, &label),
                shape(id + 1, y + 300_000, &format!("{before}{math}")),
                shape(id + 1, y + 300_000, "")
            );
        }
        let n = s + 1;
        files.push((format!("ppt/slides/slide{n}.xml"), format!("<p:sld {NS}><p:cSld><p:spTree>{GROUP}{shapes}</p:spTree></p:cSld></p:sld>")));
        files.push((format!("ppt/slides/_rels/slide{n}.xml.rels"), relationships(&[("slideLayout", "../slideLayouts/slideLayout1.xml".into())])));
        types.push((format!("/ppt/slides/slide{n}.xml"), &slide));
        links.push(("slide", format!("slides/slide{n}.xml")));
        ids += &format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + s, links.len());
    }
    let colors: String = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"]
        .iter()
        .map(|c| format!("<a:{c}><a:srgbClr val=\"{}\"/></a:{c}>", if c.starts_with("lt") { "FFFFFF" } else { "000000" }))
        .collect();
    let font = "<a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>";
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3);
    let line = "<a:ln><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>".repeat(3);
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    files.extend([
        ("[Content_Types].xml".to_string(), content_types(&types)),
        ("_rels/.rels".into(), relationships(&[("officeDocument", "ppt/presentation.xml".into())])),
        (
            "ppt/presentation.xml".into(),
            format!("<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"9144000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>"),
        ),
        ("ppt/_rels/presentation.xml.rels".into(), relationships(&links)),
        (
            "ppt/slideMasters/slideMaster1.xml".into(),
            format!("<p:sldMaster {NS}><p:cSld><p:spTree>{GROUP}</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>"),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".into(),
            relationships(&[("slideLayout", "../slideLayouts/slideLayout1.xml".into()), ("theme", "../theme/theme1.xml".into())]),
        ),
        ("ppt/slideLayouts/slideLayout1.xml".into(), format!("<p:sldLayout {NS}><p:cSld><p:spTree>{GROUP}</p:spTree></p:cSld></p:sldLayout>")),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(), relationships(&[("slideMaster", "../slideMasters/slideMaster1.xml".into())])),
        (
            "ppt/theme/theme1.xml".into(),
            format!("<a:theme {NS} name=\"Plain\"><a:themeElements><a:clrScheme name=\"Plain\">{colors}</a:clrScheme><a:fontScheme name=\"Plain\"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name=\"Plain\"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{line}</a:lnStyleLst><a:effectStyleLst>{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"),
        ),
    ]);
    save("omml.pptx", files);
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn content_types(parts: &[(String, &str)]) -> String {
    let parts: String = parts.iter().map(|(name, kind)| format!("<Override PartName=\"{name}\" ContentType=\"{kind}\"/>")).collect();
    format!("<Types xmlns=\"{PACKAGE}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{parts}</Types>")
}

fn relationships(links: &[(&str, String)]) -> String {
    let links: String =
        links.iter().enumerate().map(|(i, (kind, target))| format!("<Relationship Id=\"rId{}\" Type=\"{OFFICE}/{kind}\" Target=\"{target}\"/>", i + 1)).collect();
    format!("<Relationships xmlns=\"{PACKAGE}/relationships\">{links}</Relationships>")
}

fn save(name: &str, files: Vec<(String, String)>) {
    let path = format!("{}/_sandbox/{name}", env!("CARGO_MANIFEST_DIR"));
    let mut zip = ZipWriter::new(File::create(&path).expect("create file"));
    for (name, content) in files {
        zip.start_file(name, SimpleFileOptions::default().compression_method(CompressionMethod::Stored)).expect("start part");
        zip.write_all(format!("{XML}{content}").as_bytes()).expect("write part");
    }
    zip.finish().expect("finish file");
    println!("wrote {path}");
}
