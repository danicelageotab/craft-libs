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

fn docx_with_parts(body: &str, rels: &[(&str, &str, &str)], extras: &[(&str, &str)]) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}</w:body></w:document>"#
    );
    let doc_rels: String = rels
        .iter()
        .map(|(id, kind, target)| {
            format!(
                r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"/>"#
            )
        })
        .collect();
    let doc_rels_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{doc_rels}</Relationships>"#
    );
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in
        [("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes()), ("word/_rels/document.xml.rels", doc_rels_xml.as_bytes())]
    {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    for (name, content) in extras {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(content.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn part_xml(bytes: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn markerless_moves_in_header_and_footer_stay_moves() {
    let hdr_text = "Confidential Header Clause";
    let ftr_text = "Footer Notice Rev 2";
    let hdr = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{}{}{}</w:hdr>"#,
        moved("moveFrom", hdr_text),
        p("Header middle."),
        moved("moveTo", hdr_text),
    );
    let ftr = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{}{}{}</w:ftr>"#,
        moved("moveFrom", ftr_text),
        p("Footer middle."),
        moved("moveTo", ftr_text),
    );
    let body = format!(
        r#"{}<w:sectPr><w:headerReference w:type="default" r:id="rId2"/><w:footerReference w:type="default" r:id="rId3"/></w:sectPr>"#,
        p("Body text.")
    );
    let bytes = docx_with_parts(
        &body,
        &[("rId2", "header", "header1.xml"), ("rId3", "footer", "footer1.xml")],
        &[("word/header1.xml", &hdr), ("word/footer1.xml", &ftr)],
    );
    let out = craft_docx::write(&craft_docx::read(&bytes).unwrap()).unwrap();
    let hdr_out = part_xml(&out, "word/header1.xml");
    let ftr_out = part_xml(&out, "word/footer1.xml");
    for (label, xml) in [("header", &hdr_out), ("footer", &ftr_out)] {
        assert!(!xml.contains("<w:del ") && !xml.contains("<w:ins "), "{label}: {xml}");
        assert_eq!(xml.matches("<w:moveFrom ").count(), 1, "{label}: {xml}");
        assert_eq!(xml.matches("<w:moveTo ").count(), 1, "{label}: {xml}");
        assert_eq!(range_names(xml, "w:moveFromRangeStart"), range_names(xml, "w:moveToRangeStart"), "{label}: {xml}");
        assert_eq!(range_names(xml, "w:moveFromRangeStart").len(), 1, "{label}: {xml}");
    }
    let hdr_names = range_names(&hdr_out, "w:moveFromRangeStart");
    let ftr_names = range_names(&ftr_out, "w:moveFromRangeStart");
    assert_ne!(hdr_names, ftr_names, "header and footer moves must get distinct names");
    let back = craft_docx::read(&out).unwrap();
    assert_eq!(back.revisions.iter().filter(|r| r.move_name.is_some()).count(), 4, "{:?}", back.revisions);
}

#[test]
fn inline_section_header_markerless_move_preserves_outer_body_move() {
    let body_text = "Body clause across section break.";
    let hdr_text = "Section header moved line.";
    let hdr = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{}{}</w:hdr>"#,
        moved("moveFrom", hdr_text),
        moved("moveTo", hdr_text),
    );
    // Mid-body inline w:sectPr loads header1.xml while w:body's markerless move is still being read.
    let sect_para =
        r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId2"/></w:sectPr></w:pPr><w:r><w:t>Section break.</w:t></w:r></w:p>"#;
    let body = format!("{}{}{}", moved("moveFrom", body_text), sect_para, moved("moveTo", body_text));
    let bytes = docx_with_parts(&body, &[("rId2", "header", "header1.xml")], &[("word/header1.xml", &hdr)]);
    let out = craft_docx::write(&craft_docx::read(&bytes).unwrap()).unwrap();
    let doc_out = part_xml(&out, "word/document.xml");
    let hdr_out = part_xml(&out, "word/header1.xml");
    for (label, xml) in [("body", &doc_out), ("header", &hdr_out)] {
        assert!(!xml.contains("<w:del ") && !xml.contains("<w:ins "), "{label}: {xml}");
        assert_eq!(xml.matches("<w:moveFrom ").count(), 1, "{label}: {xml}");
        assert_eq!(xml.matches("<w:moveTo ").count(), 1, "{label}: {xml}");
        assert_eq!(range_names(xml, "w:moveFromRangeStart"), range_names(xml, "w:moveToRangeStart"), "{label}: {xml}");
    }
    assert_ne!(
        range_names(&doc_out, "w:moveFromRangeStart"),
        range_names(&hdr_out, "w:moveFromRangeStart"),
        "body and header moves must not collide"
    );
}

#[test]
fn markerless_move_in_footnote_stays_a_move_and_does_not_pair_across_stories() {
    let fn_text = "Footnote moved phrase.";
    let orphan_text = "Unpaired cross-story text.";
    let footnotes = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnote w:id="1">{}{}{}</w:footnote></w:footnotes>"#,
        moved("moveFrom", fn_text),
        moved("moveTo", fn_text),
        moved("moveFrom", orphan_text),
    );
    let body = format!(r#"<w:p><w:r><w:t>Ref</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>{}"#, moved("moveTo", orphan_text),);
    let bytes = docx_with_parts(&body, &[("rId2", "footnotes", "footnotes.xml")], &[("word/footnotes.xml", &footnotes)]);
    let out = craft_docx::write(&craft_docx::read(&bytes).unwrap()).unwrap();
    let fn_out = part_xml(&out, "word/footnotes.xml");
    let doc_out = part_xml(&out, "word/document.xml");
    assert_eq!(fn_out.matches("<w:moveFrom ").count(), 1, "{fn_out}");
    assert_eq!(fn_out.matches("<w:moveTo ").count(), 1, "{fn_out}");
    assert!(fn_out.contains("<w:del "), "unpaired footnote moveFrom stays del: {fn_out}");
    assert!(doc_out.contains("<w:ins "), "unpaired body moveTo stays ins: {doc_out}");
    assert!(!doc_out.contains("<w:moveTo "), "must not pair across stories: {doc_out}");
}
