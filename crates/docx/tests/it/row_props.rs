//! Row properties a save must keep (`w:trPr`, ECMA-376 Part 1 §17.4): row alignment, hidden rows,
//! cell spacing, and the row properties of a table style. Fixtures are hand-written from the spec.

use std::io::{Read, Write};

use craft_wordmodel::props::Align;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn docx(body: &str, styles: Option<&str>) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let doc = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#);
    let mut parts = vec![("_rels/.rels", root.to_string()), ("word/document.xml", doc)];
    if let Some(s) = styles {
        parts.push(("word/_rels/document.xml.rels", rels.to_string()));
        parts.push(("word/styles.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W}">{s}</w:styles>"#)));
    }
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in parts {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(xml.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn table(rows: usize, trpr: &str, tblpr: &str) -> String {
    let row = format!(r#"<w:tr>{trpr}<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr>"#);
    format!(
        r#"<w:tbl><w:tblPr>{tblpr}<w:tblW w:w="2000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid>{}</w:tbl><w:p/>"#,
        row.repeat(rows)
    )
}

/// Where each of `names` first appears in `xml`.
fn positions(xml: &str, names: &[&str]) -> Vec<usize> {
    names.iter().map(|n| xml.find(n).unwrap_or_else(|| panic!("{n} missing: {xml}"))).collect()
}

#[test]
fn row_alignment_hidden_and_cell_spacing_round_trip_on_every_row() {
    let trpr = r#"<w:trPr><w:hidden/><w:jc w:val="center"/><w:tblCellSpacing w:w="20" w:type="dxa"/><w:cantSplit/></w:trPr>"#;
    let out = craft_docx::write(&craft_docx::read(&docx(&table(3, trpr, ""), None)).unwrap()).unwrap();
    let xml = part(&out, "word/document.xml");
    for name in ["<w:jc w:val=\"center\"/>", "<w:hidden/>", "<w:tblCellSpacing ", "<w:cantSplit/>"] {
        assert_eq!(xml.matches(name).count(), 3, "{name}: {xml}");
    }
    // In the schema's order.
    let row = xml.split("<w:trPr>").nth(1).and_then(|s| s.split("</w:trPr>").next()).unwrap();
    let at = positions(row, &["<w:cantSplit", "<w:tblCellSpacing", "<w:jc", "<w:hidden"]);
    assert!(at.is_sorted(), "{row}");
    let back = craft_docx::read(&out).unwrap();
    let t = back.body.iter().find_map(|b| b.as_table()).unwrap();
    for r in &t.rows {
        assert_eq!(r.props.align, Some(Align::Center));
        assert!(r.props.hidden && r.props.cant_split);
        assert!(r.props.cell_spacing.is_some_and(|v| v > 0.0), "{:?}", r.props.cell_spacing);
    }
}

#[test]
fn a_table_styles_row_properties_round_trip() {
    let style = r#"<w:style w:type="table" w:styleId="Contract"><w:name w:val="Contract"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/></w:tblPr><w:trPr><w:cantSplit/><w:jc w:val="center"/></w:trPr><w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr></w:tblStylePr></w:style>"#;
    let body = table(2, "", r#"<w:tblStyle w:val="Contract"/>"#);
    let out = craft_docx::write(&craft_docx::read(&docx(&body, Some(style))).unwrap()).unwrap();
    let xml = part(&out, "word/styles.xml");
    let st = xml.split(r#"w:styleId="Contract""#).nth(1).and_then(|s| s.split("</w:style>").next()).unwrap();
    assert!(st.contains("<w:trPr><w:cantSplit/><w:jc w:val=\"center\"/></w:trPr>"), "{st}");
    // CT_Style: the row properties after the table properties, before the conditional parts.
    let at = positions(st, &["<w:tblPr>", "<w:trPr>", "<w:tblStylePr"]);
    assert!(at.is_sorted(), "{st}");
    let back = craft_docx::read(&out).unwrap();
    let row = back.styles.get("Contract").and_then(|s| s.table.as_ref()).and_then(|t| t.row.as_ref()).expect("the style keeps its row properties");
    assert!(row.cant_split);
    assert_eq!(row.align, Some(Align::Center));
}

#[test]
fn explicit_row_off_markers_round_trip_on_rows_and_styles() {
    let trpr = r#"<w:trPr><w:cantSplit w:val="0"/><w:tblHeader w:val="0"/></w:trPr>"#;
    let style = r#"<w:style w:type="table" w:styleId="Contract"><w:name w:val="Contract"/><w:trPr><w:cantSplit w:val="0"/><w:tblHeader w:val="0"/></w:trPr></w:style>"#;
    let body = table(2, trpr, r#"<w:tblStyle w:val="Contract"/>"#);
    let doc = craft_docx::read(&docx(&body, Some(style))).unwrap();
    let out = craft_docx::write(&doc).unwrap();
    let doc_xml = part(&out, "word/document.xml");
    assert_eq!(doc_xml.matches(r#"<w:cantSplit w:val="0"/>"#).count(), 2, "{doc_xml}");
    assert_eq!(doc_xml.matches(r#"<w:tblHeader w:val="0"/>"#).count(), 2, "{doc_xml}");
    let styles_xml = part(&out, "word/styles.xml");
    let st = styles_xml.split(r#"w:styleId="Contract""#).nth(1).and_then(|s| s.split("</w:style>").next()).unwrap();
    assert!(st.contains(r#"<w:trPr><w:cantSplit w:val="0"/><w:tblHeader w:val="0"/></w:trPr>"#), "{st}");
    let back = craft_docx::read(&out).unwrap();
    let tbl = back.body.iter().find_map(|b| b.as_table()).unwrap();
    for r in &tbl.rows {
        assert!(!r.props.cant_split && r.props.cant_split_off);
        assert!(!r.props.header && r.props.header_off);
    }
    let srow = back.styles.get("Contract").and_then(|s| s.table.as_ref()).and_then(|t| t.row.as_ref()).unwrap();
    assert!(!srow.cant_split && srow.cant_split_off);
    assert!(!srow.header && srow.header_off);
}

#[test]
fn unnamed_table_style_omits_w_name_on_round_trip() {
    let styles = concat!(
        r#"<w:style w:type="table" w:styleId="Table1"><w:tblPr><w:tblCellMar><w:top w:w="0" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#,
        r#"<w:style w:type="table" w:styleId="NamedTable"><w:name w:val="Named Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/></w:tblPr></w:style>"#,
    );
    let body = table(2, "", r#"<w:tblStyle w:val="Table1"/>"#);
    let doc = craft_docx::read(&docx(&body, Some(styles))).unwrap();
    let unnamed = doc.styles.get("Table1").unwrap();
    assert_eq!(unnamed.name, "Table1");
    assert!(unnamed.omit_name);
    let named = doc.styles.get("NamedTable").unwrap();
    assert_eq!(named.name, "Named Table");
    assert!(!named.omit_name);

    let out = craft_docx::write(&doc).unwrap();
    let styles_xml = part(&out, "word/styles.xml");
    let t1 = styles_xml.split(r#"w:styleId="Table1""#).nth(1).and_then(|s| s.split("</w:style>").next()).unwrap();
    assert!(!t1.contains("<w:name"), "unnamed style must not gain <w:name>: {t1}");
    let nt = styles_xml.split(r#"w:styleId="NamedTable""#).nth(1).and_then(|s| s.split("</w:style>").next()).unwrap();
    assert!(nt.contains(r#"<w:name w:val="Named Table"/>"#), "named style keeps <w:name>: {nt}");

    let back = craft_docx::read(&out).unwrap();
    assert!(back.styles.get("Table1").unwrap().omit_name);
    assert!(!back.styles.get("NamedTable").unwrap().omit_name);
}
