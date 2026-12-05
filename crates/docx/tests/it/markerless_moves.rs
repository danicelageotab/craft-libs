//! Tracked moves written without move ranges (`w:moveFrom` / `w:moveTo` outside any
//! `w:moveFromRangeStart` / `w:moveToRangeStart`, ECMA-376 §17.13.5.22–25). Fixtures are
//! hand-written from the spec.

use std::collections::HashSet;
use std::io::{Read, Write};

use craft_wordmodel::RevisionKind;

const BY: &str = r#"w:author="Partner Counsel" w:date="2026-12-01T10:00:00Z""#;

fn docx(body: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn document_xml(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

fn p(text: &str) -> String {
    format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
}

fn moved(tag: &str, text: &str) -> String {
    format!(r#"<w:p><w:{tag} w:id="7" {BY}><w:r><w:t>{text}</w:t></w:r></w:{tag}></w:p>"#)
}

/// A paragraph moved whole: its text and its mark.
fn moved_para(tag: &str, text: &str) -> String {
    format!(r#"<w:p><w:pPr><w:rPr><w:{tag} w:id="8" {BY}/></w:rPr></w:pPr><w:{tag} w:id="9" {BY}><w:r><w:t>{text}</w:t></w:r></w:{tag}></w:p>"#)
}

/// The `w:name` of each range start with tag `tag` in `xml`.
fn range_names(xml: &str, tag: &str) -> Vec<String> {
    xml.split(&format!("<{tag} ")).skip(1).filter_map(|s| s.split("w:name=\"").nth(1).and_then(|n| n.split('"').next()).map(str::to_string)).collect()
}

fn round_trip(body: &str) -> (String, craft_wordmodel::Document) {
    let out = craft_docx::write(&craft_docx::read(&docx(body)).unwrap()).unwrap();
    (document_xml(&out), craft_docx::read(&out).unwrap())
}

#[test]
fn a_move_without_ranges_stays_a_move() {
    let text = "Clause 2. Term of five years.";
    let body = format!("{}{}{}{}", p("Clause 1."), moved("moveFrom", text), p("Clause 3."), moved("moveTo", text));
    let (xml, back) = round_trip(&body);
    assert_eq!(xml.matches("<w:moveFrom ").count(), 1, "{xml}");
    assert_eq!(xml.matches("<w:moveTo ").count(), 1, "{xml}");
    assert!(!xml.contains("<w:del ") && !xml.contains("<w:ins "), "{xml}");
    let (from, to) = (range_names(&xml, "w:moveFromRangeStart"), range_names(&xml, "w:moveToRangeStart"));
    assert!(!from.is_empty() && from == to, "both ends carry one name: {xml}");
    for r in &back.revisions {
        assert_eq!((r.author.as_str(), r.date.as_str()), ("Partner Counsel", "2026-12-01T10:00:00Z"));
        assert!(r.move_name.is_some(), "{r:?}");
    }
}

#[test]
fn moved_paragraphs_without_ranges_are_one_move() {
    let texts = ["Moved clause 0.", "Moved clause 1.", "Moved clause 2."];
    let from: String = texts.iter().map(|t| moved_para("moveFrom", t)).collect();
    let to: String = texts.iter().map(|t| moved_para("moveTo", t)).collect();
    let (xml, back) = round_trip(&format!("{}{from}{}{to}", p("Clause 1."), p("Clause 3.")));
    assert!(!xml.contains("<w:del ") && !xml.contains("<w:ins "), "{xml}");
    let names: HashSet<_> = back.revisions.iter().map(|r| r.move_name.clone()).collect();
    assert_eq!(names.len(), 1, "{:?}", back.revisions);
    assert!(names.iter().all(Option::is_some));
}

#[test]
fn markerless_move_pairing_distinguishes_hyphen_runs() {
    let moved_hyphen = |tag, id, hyphen| format!(r#"<w:p><w:{tag} w:id="{id}" {BY}><w:r><w:{hyphen}/></w:r></w:{tag}></w:p>"#);
    for (to_hyphen, paired) in [("noBreakHyphen", true), ("softHyphen", false)] {
        let body = format!("{}{}{}", moved_hyphen("moveFrom", 7, "noBreakHyphen"), p("Separator"), moved_hyphen("moveTo", 8, to_hyphen));
        let (xml, doc) = round_trip(&body);
        assert_eq!(doc.revisions.len(), 2, "{xml}");
        assert_eq!(doc.revisions[0].kind, RevisionKind::Delete, "{xml}");
        assert_eq!(doc.revisions[1].kind, RevisionKind::Insert, "{xml}");
        assert!(doc.revisions.iter().all(|r| r.move_name.is_some() == paired), "{xml}");
    }
}

#[test]
fn markerless_moves_do_not_pair_empty_stretches() {
    let empty_move = |tag, id| format!(r#"<w:p><w:{tag} w:id="{id}" {BY}><w:r><w:t/></w:r></w:{tag}></w:p>"#);
    let body = format!("{}{}{}", empty_move("moveFrom", 7), p("Separator"), empty_move("moveTo", 8));
    let doc = craft_docx::read(&docx(&body)).unwrap();
    assert_eq!(doc.revisions.len(), 2);
    assert!(doc.revisions.iter().all(|r| r.move_name.is_none()), "{:?}", doc.revisions);
}

#[test]
fn moves_without_ranges_pair_only_the_same_text() {
    let body = format!("{}{}{}", moved("moveFrom", "Clause 2. Term of five years."), p("Clause 3."), moved("moveTo", "Clause 2. Term of ten years."));
    let (xml, back) = round_trip(&body);
    assert!(!xml.contains("<w:moveFrom") && !xml.contains("<w:moveTo"), "{xml}");
    assert_eq!(xml.matches("<w:del ").count(), 1, "{xml}");
    assert_eq!(xml.matches("<w:ins ").count(), 1, "{xml}");
    assert!(back.revisions.iter().all(|r| r.move_name.is_none()));
    let kinds: HashSet<_> = back.revisions.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, HashSet::from([RevisionKind::Delete, RevisionKind::Insert]));
}

#[test]
fn a_move_without_ranges_keeps_apart_from_a_named_one() {
    let text = "Clause 2. Term of five years.";
    let ranged = |tag: &str, range: &str, id: &str| {
        format!(
            r#"<w:p><w:{range}RangeStart w:id="{id}" w:name="move1" {BY}/><w:{tag} w:id="2{id}" {BY}><w:r><w:t>Named.</w:t></w:r></w:{tag}><w:{range}RangeEnd w:id="{id}"/></w:p>"#
        )
    };
    let body = format!(
        "{}{}{}{}{}",
        ranged("moveFrom", "moveFrom", "1"),
        moved("moveFrom", text),
        p("Clause 3."),
        ranged("moveTo", "moveTo", "3"),
        moved("moveTo", text)
    );
    let (xml, back) = round_trip(&body);
    assert!(!xml.contains("<w:del ") && !xml.contains("<w:ins "), "{xml}");
    assert_eq!(xml.matches("<w:moveFrom ").count(), 2, "{xml}");
    assert_eq!(xml.matches("<w:moveTo ").count(), 2, "{xml}");
    let from: HashSet<_> = range_names(&xml, "w:moveFromRangeStart").into_iter().collect();
    let to: HashSet<_> = range_names(&xml, "w:moveToRangeStart").into_iter().collect();
    assert_eq!(from.len(), 2, "{xml}");
    assert_eq!(from, to, "{xml}");
    assert!(from.contains("move1"), "{xml}");
    assert_eq!(back.revisions.iter().filter(|r| r.move_name.is_some()).count(), 4, "{:?}", back.revisions);
}
