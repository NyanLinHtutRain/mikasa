use super::{common, conversion, libreoffice};
use mikasa_core::catalog::Format;
use mikasa_core::sidecar::{Sidecars, Tool};
use mikasa_engines::libreoffice::find_soffice;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;
use zip::ZipArchive;

const LETTER: &str = "BT /F1 14 Tf 20 160 Td (Hello from a PDF) Tj ET\n";
const TABLE: &str = "BT /F1 12 Tf 20 160 Td (Name) Tj 150 0 Td (Amount) Tj ET\nBT /F1 12 Tf 20 140 Td (Ann Lee) Tj 150 0 Td (3) Tj ET\n";
const NOTES: &str = "BT /F1 12 Tf 20 160 Td (Notes) Tj ET\n";

/// LibreOffice, plus the bundled `mutool` that the tests make PDFs with and XLSX reads layouts with.
fn pdf_tools() -> Option<(TempDir, Sidecars)> {
    libreoffice()?;
    let (bin, sidecars) = common::sidecars(&[Tool::Mutool]);
    Some((bin, sidecars.with_soffice(find_soffice(None))))
}

/// A PDF of 400 by 200 point pages, one per content stream, written with `mutool create`.
fn pdf(sidecars: &Sidecars, dir: &Path, name: &str, pages: &[&str]) -> PathBuf {
    let mut args = vec!["create".to_string(), "-o".into(), format!("{name}.pdf")];
    for (index, content) in pages.iter().enumerate() {
        let page = format!("{name}-{index}.txt");
        let content = format!("%%MediaBox 0 0 400 200\n%%Font F1 Helvetica\n{content}");
        fs::write(dir.join(&page), content).unwrap();
        args.push(page);
    }
    let status = Command::new(sidecars.path(Tool::Mutool))
        .args(&args)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(status.success(), "mutool {args:?}");
    dir.join(format!("{name}.pdf"))
}

fn zip_entry(path: &Path, name: &str) -> String {
    let mut archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[tokio::test]
#[ignore = "needs LibreOffice"]
async fn text_pdf_converts_to_docx_with_a_best_effort_note() {
    let Some((_bin, sidecars)) = pdf_tools() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let input = pdf(&sidecars, dir.path(), "letter", &[LETTER]);
    let output = conversion(&sidecars, &input, Format::Docx).await;
    assert!(output.text.unwrap().contains("best effort"));
    let document = zip_entry(&output.files[0], "word/document.xml");
    assert!(document.contains("Hello"), "{document}");
}

#[tokio::test]
#[ignore = "needs LibreOffice"]
async fn table_pdf_converts_to_xlsx_with_one_sheet_per_page() {
    let Some((_bin, sidecars)) = pdf_tools() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let input = pdf(&sidecars, dir.path(), "report", &[TABLE, NOTES]);
    let output = conversion(&sidecars, &input, Format::Xlsx).await;
    assert!(output.text.unwrap().contains("best effort"));
    let xlsx = &output.files[0];
    let workbook = zip_entry(xlsx, "xl/workbook.xml");
    for sheet in [r#"name="Page 1""#, r#"name="Page 2""#] {
        assert!(workbook.contains(sheet), "{workbook}");
    }
    let strings = zip_entry(xlsx, "xl/sharedStrings.xml");
    for text in ["Name", "Amount", "Ann Lee", "Notes"] {
        assert!(strings.contains(text), "{strings}");
    }
    let first = zip_entry(xlsx, "xl/worksheets/sheet1.xml");
    assert!(
        first.contains(r#"r="B2""#) && first.contains("<v>3</v>"),
        "{first}"
    );
}
