use super::failed;
use mikasa_core::errors::OpError;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};
const STYLES: &str = "word/styles.xml";
const BORDERS: &str = r#"<w:tblBorders>
        <w:top w:val="single" w:sz="4" w:space="0" w:color="808080" />
        <w:left w:val="single" w:sz="4" w:space="0" w:color="808080" />
        <w:bottom w:val="single" w:sz="4" w:space="0" w:color="808080" />
        <w:right w:val="single" w:sz="4" w:space="0" w:color="808080" />
        <w:insideH w:val="single" w:sz="4" w:space="0" w:color="808080" />
        <w:insideV w:val="single" w:sz="4" w:space="0" w:color="808080" />
      </w:tblBorders>
      "#;
/// Gives the `Table` style of the .docx at `path` visible borders, which pandoc's own style lacks.
pub(super) fn add(path: &Path) -> Result<(), OpError> {
    let mut archive = ZipArchive::new(Cursor::new(fs::read(path)?)).map_err(failed)?;
    let mut zip = ZipWriter::new(File::create(path)?);
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(failed)?;
        if entry.name().map_err(failed)? != STYLES {
            zip.raw_copy_file(entry).map_err(failed)?;
            continue;
        }
        let mut xml = String::new();
        entry.read_to_string(&mut xml)?;
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(STYLES, options).map_err(failed)?;
        zip.write_all(with_borders(&xml).as_bytes())?;
    }
    zip.finish().map_err(failed)?;
    Ok(())
}
/// Inserts the borders before the cell margins of the `Table` style, where the schema wants them.
fn with_borders(xml: &str) -> String {
    let insert_at = xml.find("w:styleId=\"Table\"").and_then(|style| {
        let end = xml[style..]
            .find("</w:style>")
            .map_or(xml.len(), |at| style + at);
        let table = &xml[style..end];
        let margins = table.find("<w:tblCellMar>")?;
        (!table.contains("<w:tblBorders>")).then_some(style + margins)
    });
    match insert_at {
        Some(at) => format!("{}{BORDERS}{}", &xml[..at], &xml[at..]),
        None => xml.to_owned(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const STYLES_XML: &str = "<w:styles><w:style w:styleId=\"Table\"><w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\" />\n      <w:tblCellMar><w:top w:w=\"0\" /></w:tblCellMar></w:tblPr></w:style><w:style w:styleId=\"Other\"><w:tblPr><w:tblCellMar /></w:tblPr></w:style></w:styles>";
    fn package(path: &Path) {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        let options = SimpleFileOptions::default();
        zip.start_file("word/document.xml", options).unwrap();
        zip.write_all(b"<w:document/>").unwrap();
        zip.start_file(STYLES, options).unwrap();
        zip.write_all(STYLES_XML.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    fn read(path: &Path, name: &str) -> String {
        let mut archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
        let mut text = String::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    }
    #[test]
    fn adds_borders_between_indent_and_cell_margins() {
        let dir = tempfile::tempdir().unwrap();
        let docx = dir.path().join("t.docx");
        package(&docx);
        add(&docx).unwrap();
        let styles = read(&docx, STYLES);
        let indent = styles.find("<w:tblInd").unwrap();
        let borders = styles.find("<w:tblBorders>").unwrap();
        let margins = styles.find("<w:tblCellMar>").unwrap();
        assert!(indent < borders && borders < margins);
        assert_eq!(styles.matches("<w:tblBorders>").count(), 1);
        assert_eq!(read(&docx, "word/document.xml"), "<w:document/>");
    }
    #[test]
    fn does_not_add_borders_twice() {
        let once = with_borders(STYLES_XML);
        assert_eq!(with_borders(&once), once);
    }
}
