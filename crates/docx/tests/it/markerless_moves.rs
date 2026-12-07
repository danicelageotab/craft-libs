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
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:v="urn:schemas-microsoft-com:vml"><w:body>{body}</w:body></w:document>"#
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

/// The `w:id` of each range marker with tag `tag` in `xml`.
fn range_ids(xml: &str, tag: &str) -> Vec<String> {
    xml.split(&format!("<{tag} ")).skip(1).filter_map(|s| s.split("w:id=\"").nth(1).and_then(|n| n.split('"').next()).map(str::to_string)).collect()
}

/// Split `xml` into the outer story (with all `<w:txbxContent>…</w:txbxContent>` removed) and the
/// raw XML of each `<w:txbxContent>…</w:txbxContent>` block.
fn split_txbx(xml: &str) -> (String, Vec<String>) {
    let mut outer = String::with_capacity(xml.len());
    let mut boxes = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<w:txbxContent>") {
        outer.push_str(&rest[..start]);
        let after_start = &rest[start..];
        let end = after_start.find("</w:txbxContent>").expect("unclosed w:txbxContent") + "</w:txbxContent>".len();
        boxes.push(after_start[..end].to_string());
        rest = &after_start[end..];
    }
    outer.push_str(rest);
    (outer, boxes)
}

fn assert_balanced_story_ranges(label: &str, xml: &str) {
    for (start_tag, end_tag) in [("w:moveFromRangeStart", "w:moveFromRangeEnd"), ("w:moveToRangeStart", "w:moveToRangeEnd")] {
        let starts: HashSet<_> = range_ids(xml, start_tag).into_iter().collect();
        let ends: HashSet<_> = range_ids(xml, end_tag).into_iter().collect();
        assert!(!starts.is_empty(), "{label}: expected {start_tag} in {xml}");
        assert_eq!(starts, ends, "{label}: {start_tag} ids != {end_tag} ids in {xml}");
    }
    let from_names: HashSet<_> = range_names(xml, "w:moveFromRangeStart").into_iter().collect();
    let to_names: HashSet<_> = range_names(xml, "w:moveToRangeStart").into_iter().collect();
    assert_eq!(from_names, to_names, "{label}: moveFrom/moveTo names mismatch in {xml}");
}

fn textbox_drawing(id: u32, inner: &str) -> String {
    format!(
        r#"<w:drawing><wp:inline><wp:extent cx="1828800" cy="914400"/><wp:docPr id="{id}" name="Box {id}"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:prstGeom prst="rect"/></wps:spPr><wps:txbx><w:txbxContent>{inner}</w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing>"#
    )
}

#[test]
fn markerless_moves_in_textbox_stay_moves_and_close_within_textbox() {
    let inline_text = "Textbox inline moved phrase.";
    let whole_para_text = "Textbox whole moved paragraph.";
    let body_text = "Outer body moved phrase.";
    let tb_inner = format!(
        "{}{}{}{}{}",
        moved("moveFrom", inline_text),
        p("Textbox middle."),
        moved("moveTo", inline_text),
        moved_para("moveFrom", whole_para_text),
        // Trailing moved paragraph mark leaves open_moves non-empty until </w:txbxContent> flushes.
        moved_para("moveTo", whole_para_text),
    );
    let body = format!("{}<w:p><w:r>{}</w:r></w:p>{}", moved("moveFrom", body_text), textbox_drawing(1, &tb_inner), moved("moveTo", body_text),);
    let (xml, back) = round_trip(&body);
    assert!(!xml.contains("<w:del ") && !xml.contains("<w:ins "), "{xml}");
    let (outer, boxes) = split_txbx(&xml);
    assert!(!boxes.is_empty(), "expected w:txbxContent in {xml}");
    assert_balanced_story_ranges("outer body", &outer);
    let outer_names: HashSet<_> = range_names(&outer, "w:moveFromRangeStart").into_iter().collect();
    let outer_ids: HashSet<_> = range_ids(&outer, "w:moveFromRangeStart").into_iter().chain(range_ids(&outer, "w:moveToRangeStart")).collect();
    for (idx, tb) in boxes.iter().enumerate() {
        assert_balanced_story_ranges(&format!("textbox[{idx}]"), tb);
        assert_eq!(tb.matches("<w:moveFrom ").count(), 3, "textbox[{idx}]: {tb}");
        assert_eq!(tb.matches("<w:moveTo ").count(), 3, "textbox[{idx}]: {tb}");
        let tb_names: HashSet<_> = range_names(tb, "w:moveFromRangeStart").into_iter().collect();
        assert_eq!(tb_names.len(), 2, "textbox[{idx}] needs distinct names for inline and whole-para moves: {tb}");
        assert!(outer_names.is_disjoint(&tb_names), "body and textbox move names must not collide: {xml}");
        let tb_ids: HashSet<_> = range_ids(tb, "w:moveFromRangeStart").into_iter().chain(range_ids(tb, "w:moveToRangeStart")).collect();
        assert!(outer_ids.is_disjoint(&tb_ids), "body and textbox range ids must not leak across stories: {xml}");
    }
    assert!(back.revisions.iter().all(|r| r.move_name.is_some()), "{:?}", back.revisions);
    let distinct_moves: HashSet<_> = back.revisions.iter().filter_map(|r| r.move_name.as_deref()).collect();
    assert_eq!(distinct_moves.len(), 3, "expected 1 outer + 2 textbox moves: {:?}", back.revisions);
}

#[test]
fn textbox_inside_outer_move_range_isolates_story_moves() {
    // Direct mc:AlternateContent under w:p (runs.rs:126) exercises Scan::blocks skipping drawings,
    // while the second textbox after w:moveFromRangeEnd exercises preserving outer closed_here for
    // the outer paragraph mark.
    let tb_inner =
        format!("{}{}{}", p("Plain box intro."), moved_para("moveFrom", "Nested box moved para."), moved_para("moveTo", "Nested box moved para."),);
    let direct_mc_box = format!(
        r#"<mc:AlternateContent><mc:Choice Requires="wps"><w:r>{}</w:r></mc:Choice><mc:Fallback><w:r><w:pict><v:shape style="width:100pt;height:40pt"><v:textbox><w:txbxContent>{}</w:txbxContent></v:textbox></v:shape></w:pict></w:r></mc:Fallback></mc:AlternateContent>"#,
        textbox_drawing(1, &tb_inner),
        p("Fallback box."),
    );
    let trailing_box = format!("<w:r>{}</w:r>", textbox_drawing(2, &p("After range end.")));
    let from_para = format!(
        r#"<w:p><w:pPr><w:rPr><w:moveFrom w:id="10" {BY}/></w:rPr></w:pPr><w:moveFromRangeStart w:id="1" w:name="outerMove" {BY}/><w:moveFrom w:id="11" {BY}><w:r><w:t>Before box </w:t></w:r></w:moveFrom>{direct_mc_box}<w:moveFrom w:id="12" {BY}><w:r><w:t>after box.</w:t></w:r></w:moveFrom><w:moveFromRangeEnd w:id="1"/>{trailing_box}</w:p>"#
    );
    let to_para = format!(
        r#"<w:p><w:pPr><w:rPr><w:moveTo w:id="20" {BY}/></w:rPr></w:pPr><w:moveToRangeStart w:id="2" w:name="outerMove" {BY}/><w:moveTo w:id="21" {BY}><w:r><w:t>Before box </w:t></w:r></w:moveTo><w:moveTo w:id="22" {BY}><w:r><w:t>after box.</w:t></w:r></w:moveTo><w:moveToRangeEnd w:id="2"/></w:p>"#
    );
    let (xml, back) = round_trip(&format!("{from_para}{to_para}"));
    assert!(!xml.contains("<w:del ") && !xml.contains("<w:ins "), "outer mark and textbox moves must not degrade: {xml}");
    let (outer, boxes) = split_txbx(&xml);
    assert_balanced_story_ranges("outer body", &outer);
    let outer_names: HashSet<_> = range_names(&outer, "w:moveFromRangeStart").into_iter().collect();
    assert_eq!(outer_names, HashSet::from(["outerMove".to_string()]), "{outer}");
    let outer_ids: HashSet<_> = range_ids(&outer, "w:moveFromRangeStart").into_iter().chain(range_ids(&outer, "w:moveToRangeStart")).collect();

    let moved_boxes: Vec<_> = boxes.iter().filter(|tb| tb.contains("Nested box moved para.")).collect();
    assert!(!moved_boxes.is_empty(), "expected nested moved textbox in {xml}");
    for (idx, tb) in moved_boxes.iter().enumerate() {
        assert_balanced_story_ranges(&format!("nested_box[{idx}]"), tb);
        let tb_names: HashSet<_> = range_names(tb, "w:moveFromRangeStart").into_iter().collect();
        assert!(outer_names.is_disjoint(&tb_names), "nested box must not inherit outerMove: {tb}");
        let tb_ids: HashSet<_> = range_ids(tb, "w:moveFromRangeStart").into_iter().chain(range_ids(tb, "w:moveToRangeStart")).collect();
        assert!(outer_ids.is_disjoint(&tb_ids), "nested box must not close/leak outer range ids: {xml}");
    }
    let plain_boxes: Vec<_> = boxes.iter().filter(|tb| tb.contains("After range end.")).collect();
    assert!(!plain_boxes.is_empty(), "expected trailing plain textbox in {xml}");
    for tb in plain_boxes {
        assert!(!tb.contains("RangeStart") && !tb.contains("RangeEnd"), "plain box must not emit range markers: {tb}");
    }
    assert!(back.revisions.iter().all(|r| r.move_name.is_some()), "{:?}", back.revisions);
    let distinct_moves: HashSet<_> = back.revisions.iter().filter_map(|r| r.move_name.as_deref()).collect();
    assert_eq!(distinct_moves.len(), 2, "expected outerMove + nested textbox move: {:?}", back.revisions);
}

#[test]
fn direct_mc_alternate_content_drawing_does_not_pair_with_outer_story() {
    // Direct mc:AlternateContent -> w:drawing -> w:txbxContent under w:p (without w:r) must not
    // be descended by Scan::blocks, or an inner w:moveTo would falsely pair with an outer w:moveFrom.
    let shared = "Same phrase across story boundary.";
    let direct_drawing = format!(
        r#"<mc:AlternateContent><mc:Choice Requires="wps">{}</mc:Choice></mc:AlternateContent>"#,
        textbox_drawing(1, &moved("moveTo", shared)),
    );
    let body = format!(r#"<w:p><w:moveFrom w:id="7" {BY}><w:r><w:t>{shared}</w:t></w:r></w:moveFrom>{direct_drawing}</w:p>"#);
    let (xml, back) = round_trip(&body);
    assert!(xml.contains("<w:del "), "outer moveFrom must remain del: {xml}");
    assert!(!xml.contains("<w:moveFrom") && !xml.contains("<w:moveTo"), "must not pair across stories: {xml}");
    assert!(back.revisions.iter().all(|r| r.move_name.is_none()), "{:?}", back.revisions);
}
