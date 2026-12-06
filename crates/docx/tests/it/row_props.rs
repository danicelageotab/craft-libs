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

/// Conditional `w:tblStylePr/w:trPr` round-trips across direct+conditional styles, unnamed styles
/// (omitted `w:name`), and ambient named styles (GEOAPP-1816 R2 extended synthetic matrix).
#[test]
fn conditional_table_style_row_properties_round_trip() {
    use craft_wordmodel::styles::TablePart;

    // Case 1: Direct w:trPr + conditional firstRow (cantSplit + tblHeader) and band1Horz (cantSplit)
    // alongside w:pPr, w:rPr and w:tcPr so CT_TblStylePr child order is verified too.
    let case1_style = concat!(
        r#"<w:style w:type="table" w:styleId="DirectAndCond">"#,
        r#"<w:name w:val="DirectAndCond"/>"#,
        r#"<w:tblPr><w:tblStyleRowBandSize w:val="1"/></w:tblPr>"#,
        r#"<w:trPr><w:cantSplit/></w:trPr>"#,
        r#"<w:tblStylePr w:type="firstRow">"#,
        r#"<w:pPr><w:jc w:val="center"/></w:pPr>"#,
        r#"<w:rPr><w:b/></w:rPr>"#,
        r#"<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>"#,
        r#"<w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="D9E2F3"/></w:tcPr>"#,
        r#"</w:tblStylePr>"#,
        r#"<w:tblStylePr w:type="band1Horz">"#,
        r#"<w:trPr><w:cantSplit/></w:trPr>"#,
        r#"</w:tblStylePr>"#,
        r#"</w:style>"#,
    );
    let out1 =
        craft_docx::write(&craft_docx::read(&docx(&table(4, "", r#"<w:tblStyle w:val="DirectAndCond"/>"#), Some(case1_style))).unwrap()).unwrap();
    let sxml1 = part(&out1, "word/styles.xml");
    let st1 = sxml1.split(r#"w:styleId="DirectAndCond""#).nth(1).and_then(|s| s.split("</w:style>").next()).unwrap();
    assert!(st1.contains(r#"<w:trPr><w:cantSplit/></w:trPr>"#), "direct w:trPr kept: {st1}");
    let first_row = st1.split(r#"<w:tblStylePr w:type="firstRow">"#).nth(1).and_then(|s| s.split("</w:tblStylePr>").next()).unwrap();
    assert!(first_row.contains(r#"<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>"#), "firstRow trPr kept: {first_row}");
    let at = positions(first_row, &["<w:pPr>", "<w:rPr>", "<w:trPr>", "<w:tcPr>"]);
    assert!(at.is_sorted(), "CT_TblStylePr child order pPr -> rPr -> trPr -> tcPr: {first_row}");
    let band1 = st1.split(r#"<w:tblStylePr w:type="band1Horz">"#).nth(1).and_then(|s| s.split("</w:tblStylePr>").next()).unwrap();
    assert!(band1.contains(r#"<w:trPr><w:cantSplit/></w:trPr>"#), "trPr-only band1Horz kept: {band1}");
    let back1 = craft_docx::read(&out1).unwrap();
    let t1 = back1.styles.get("DirectAndCond").unwrap().table.as_ref().unwrap();
    assert!(t1.row.as_ref().is_some_and(|r| r.cant_split));
    assert!(t1.part(TablePart::FirstRow).row.as_ref().is_some_and(|r| r.cant_split && r.header));
    assert!(t1.part(TablePart::Band1Horz).row.as_ref().is_some_and(|r| r.cant_split && !r.header));

    // Case 2: Conditional firstRow + omitted source w:name (no synthetic w:name added).
    let case2_style = concat!(
        r#"<w:style w:type="table" w:styleId="Table1">"#,
        r#"<w:tblPr><w:tblCellMar><w:top w:w="0" w:type="dxa"/></w:tblCellMar></w:tblPr>"#,
        r#"<w:tblStylePr w:type="firstRow"><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr></w:tblStylePr>"#,
        r#"</w:style>"#,
    );
    let out2 = craft_docx::write(&craft_docx::read(&docx(&table(3, "", r#"<w:tblStyle w:val="Table1"/>"#), Some(case2_style))).unwrap()).unwrap();
    let sxml2 = part(&out2, "word/styles.xml");
    let st2 = sxml2.split(r#"w:styleId="Table1""#).nth(1).and_then(|s| s.split("</w:style>").next()).unwrap();
    assert!(!st2.contains("<w:name"), "omitted w:name stays omitted: {st2}");
    let fr2 = st2.split(r#"<w:tblStylePr w:type="firstRow">"#).nth(1).and_then(|s| s.split("</w:tblStylePr>").next()).unwrap();
    assert!(fr2.contains(r#"<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>"#), "firstRow trPr kept: {fr2}");
    let back2 = craft_docx::read(&out2).unwrap();
    let s2 = back2.styles.get("Table1").unwrap();
    assert!(s2.omit_name);
    assert!(s2.table_part(TablePart::FirstRow).row.as_ref().is_some_and(|r| r.cant_split && r.header));

    // Case 3: Conditional firstRow + band1Horz + ambient w:name="Normal Table" + explicit off markers.
    let case3_style = concat!(
        r#"<w:style w:type="table" w:styleId="TableNormal">"#,
        r#"<w:name w:val="Normal Table"/>"#,
        r#"<w:tblPr><w:tblStyleRowBandSize w:val="1"/></w:tblPr>"#,
        r#"<w:tblStylePr w:type="firstRow"><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr></w:tblStylePr>"#,
        r#"<w:tblStylePr w:type="band1Horz"><w:trPr><w:cantSplit/><w:tblHeader w:val="0"/></w:trPr></w:tblStylePr>"#,
        r#"<w:tblStylePr w:type="wholeTable"><w:trPr><w:cantSplit w:val="0"/></w:trPr></w:tblStylePr>"#,
        r#"</w:style>"#,
    );
    let out3 =
        craft_docx::write(&craft_docx::read(&docx(&table(4, "", r#"<w:tblStyle w:val="TableNormal"/>"#), Some(case3_style))).unwrap()).unwrap();
    let sxml3 = part(&out3, "word/styles.xml");
    let st3 = sxml3.split(r#"w:styleId="TableNormal""#).nth(1).and_then(|s| s.split("</w:style>").next()).unwrap();
    assert!(st3.contains(r#"<w:name w:val="Normal Table"/>"#), "ambient w:name retained: {st3}");
    let fr3 = st3.split(r#"<w:tblStylePr w:type="firstRow">"#).nth(1).and_then(|s| s.split("</w:tblStylePr>").next()).unwrap();
    assert!(fr3.contains(r#"<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>"#), "firstRow trPr kept: {fr3}");
    let bh3 = st3.split(r#"<w:tblStylePr w:type="band1Horz">"#).nth(1).and_then(|s| s.split("</w:tblStylePr>").next()).unwrap();
    assert!(bh3.contains(r#"<w:trPr><w:cantSplit/><w:tblHeader w:val="0"/></w:trPr>"#), "band1Horz trPr kept: {bh3}");
    let wt3 = st3.split(r#"<w:tblStylePr w:type="wholeTable">"#).nth(1).and_then(|s| s.split("</w:tblStylePr>").next()).unwrap();
    assert!(wt3.contains(r#"<w:trPr><w:cantSplit w:val="0"/></w:trPr>"#), "wholeTable trPr kept: {wt3}");
    let back3 = craft_docx::read(&out3).unwrap();
    let s3 = back3.styles.get("TableNormal").unwrap();
    assert!(!s3.omit_name && s3.name == "Normal Table");
    assert!(s3.table_part(TablePart::FirstRow).row.as_ref().is_some_and(|r| r.cant_split && r.header));
    assert!(s3.table_part(TablePart::Band1Horz).row.as_ref().is_some_and(|r| r.cant_split && r.header_off));
    assert!(s3.table_part(TablePart::WholeTable).row.as_ref().is_some_and(|r| r.cant_split_off));
}

#[test]
fn based_on_table_style_overlays_conditional_row_properties() {
    use craft_wordmodel::styles::TablePart;
    let styles = concat!(
        r#"<w:style w:type="table" w:styleId="BaseTbl"><w:name w:val="BaseTbl"/>"#,
        r#"<w:trPr><w:cantSplit/></w:trPr>"#,
        r#"<w:tblStylePr w:type="firstRow"><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr></w:tblStylePr>"#,
        r#"</w:style>"#,
        r#"<w:style w:type="table" w:styleId="ChildTbl"><w:name w:val="ChildTbl"/><w:basedOn w:val="BaseTbl"/>"#,
        r#"<w:tblStylePr w:type="firstRow"><w:trPr><w:cantSplit w:val="0"/></w:trPr></w:tblStylePr>"#,
        r#"</w:style>"#,
    );
    let doc = craft_docx::read(&docx(&table(2, "", r#"<w:tblStyle w:val="ChildTbl"/>"#), Some(styles))).unwrap();
    let resolved = doc.styles.table_style("ChildTbl").unwrap();
    assert!(resolved.parts.row.as_ref().is_some_and(|r| r.cant_split), "inherits direct style row props");
    let fr = resolved.part(TablePart::FirstRow).row.unwrap();
    assert!(!fr.cant_split && fr.cant_split_off, "child explicit off overrides parent cantSplit");
    assert!(fr.header && !fr.header_off, "inherits parent tblHeader");
}
