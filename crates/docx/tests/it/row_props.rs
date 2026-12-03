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
