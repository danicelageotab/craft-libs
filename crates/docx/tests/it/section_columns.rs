//! Single-column sections omit `w:num` on `w:cols` (ECMA-376 §17.6.4), matching Word.

use std::io::{Read, Write};

use craft_wordmodel::Document;
use craft_wordmodel::section::Columns;

fn docx(body: &str) -> Vec<u8> {
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#);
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

#[test]
fn single_column_document_omits_cols_num() {
    let doc = Document::from_text("Patent application specification.");
    let bytes = craft_docx::write(&doc).unwrap();
    let xml = document_xml(&bytes);
    assert!(xml.contains(r#"<w:cols w:space="720"/>"#), "expected Word-compatible single-column w:cols: {xml}");
    assert!(!xml.contains(r#"w:num="1""#), "unexpected w:num=\"1\" in single-column document: {xml}");

    let reopened = craft_docx::read(&bytes).unwrap();
    assert_eq!(reopened.last_section.columns.count, 1);
    assert_eq!(reopened.last_section.columns.space, 36.0);
    assert!(reopened.last_section.columns.widths.is_empty());
}

#[test]
fn single_column_roundtrip_strips_explicit_num_one_and_preserves_space() {
    for input_cols in [r#"<w:cols w:space="708"/>"#, r#"<w:cols w:space="708" w:num="1"/>"#] {
        let input = docx(&format!(
            r#"<w:p><w:pPr><w:sectPr>{input_cols}</w:sectPr></w:pPr><w:r><w:t>First</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p><w:sectPr>{input_cols}</w:sectPr>"#
        ));
        let mut doc = craft_docx::read(&input).unwrap();
        for cycle in 0..2 {
            let bytes = craft_docx::write(&doc).unwrap();
            let xml = document_xml(&bytes);
            assert_eq!(xml.matches(r#"<w:cols w:space="708"/>"#).count(), 2, "cycle {cycle}: {xml}");
            assert!(!xml.contains("w:num="), "cycle {cycle}: {xml}");
            doc = craft_docx::read(&bytes).unwrap();
            assert_eq!(doc.last_section.columns.count, 1);
        }
    }
}

#[test]
fn zero_column_count_clamps_to_single_column_without_num() {
    let mut doc = Document::new();
    doc.last_section.columns.count = 0;
    let bytes = craft_docx::write(&doc).unwrap();
    let xml = document_xml(&bytes);
    assert!(xml.contains(r#"<w:cols w:space="720"/>"#), "{xml}");
    assert!(!xml.contains("w:num="), "{xml}");
}

#[test]
fn multi_column_equal_and_unequal_keep_num_attribute() {
    let mut equal = Document::new();
    equal.last_section.columns = Columns { count: 2, space: 36.0, separator: true, widths: Vec::new() };
    let bytes = craft_docx::write(&equal).unwrap();
    let xml = document_xml(&bytes);
    assert!(xml.contains(r#"<w:cols w:space="720" w:num="2" w:sep="1"/>"#), "{xml}");
    let reopened = craft_docx::read(&bytes).unwrap();
    assert_eq!(reopened.last_section.columns, equal.last_section.columns);

    let mut unequal = Document::new();
    unequal.last_section.columns = Columns { count: 2, space: 24.0, separator: false, widths: vec![(180.0, 24.0), (264.0, 0.0)] };
    let bytes = craft_docx::write(&unequal).unwrap();
    let xml = document_xml(&bytes);
    assert!(xml.contains(r#"<w:cols w:space="480" w:num="2" w:equalWidth="0">"#), "{xml}");
    let reopened = craft_docx::read(&bytes).unwrap();
    assert_eq!(reopened.last_section.columns, unequal.last_section.columns);
}
