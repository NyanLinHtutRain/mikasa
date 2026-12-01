mod common;
#[path = "common/jobs.rs"]
mod jobs;

use image::{Rgb, RgbImage};
use mikasa_core::catalog::Format;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::OptionValues;
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const SOURCE: &str = "# Heading One\n\nBody text with a note.[^1]\n\n- apple\n- banana\n\n| Name | Qty |\n|------|-----|\n| Pear | 3 |\n\n![dot](dot.png)\n\n[^1]: The note text.\n";
const NOISE: &str = "<w:rPr><w:rFonts w:ascii=\"Papyrus\" w:hAnsi=\"Papyrus\" /><w:color w:val=\"FF0000\" /><w:shd w:val=\"clear\" w:fill=\"FFFF00\" /></w:rPr>";

fn pandoc(sidecars: &Sidecars, args: &[&str]) -> String {
    let output = Command::new(sidecars.path(Tool::Pandoc))
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn part(package: &Path, name: &str) -> String {
    let mut archive = ZipArchive::new(File::open(package).unwrap()).unwrap();
    let mut xml = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// Rewrites `name` in the package at `path` with `change`.
fn edit_part(path: &Path, name: &str, change: impl Fn(&str) -> String) {
    let copy = path.with_extension("orig");
    fs::rename(path, &copy).unwrap();
    let mut archive = ZipArchive::new(File::open(&copy).unwrap()).unwrap();
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for index in 0..archive.len() {
        let entry = archive.by_index(index).unwrap();
        if entry.name().unwrap() != name {
            zip.raw_copy_file(entry).unwrap();
            continue;
        }
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(change(&part(&copy, name)).as_bytes())
            .unwrap();
    }
    zip.finish().unwrap();
    fs::remove_file(copy).unwrap();
}

/// A DOCX or ODT with a heading, a note, a list, a table and an image, plus colors, a stray font,
/// a double space and a zero-width space in its text.
fn messy(sidecars: &Sidecars, dir: &Path, format: Format) -> PathBuf {
    RgbImage::from_pixel(4, 4, Rgb([255, 0, 0]))
        .save(dir.join("dot.png"))
        .unwrap();
    let source = dir.join("source.md");
    fs::write(&source, SOURCE).unwrap();
    let path = dir.join(format!("doc.{}", format.id()));
    let (output, resources) = (path.to_str().unwrap(), dir.to_str().unwrap());
    let args = ["--resource-path", resources, "-f", "markdown", "-t"];
    let args = [
        &args[..],
        &[format.id(), "-o", output, source.to_str().unwrap()],
    ]
    .concat();
    pandoc(sidecars, &args);
    fs::remove_file(source).unwrap();
    fs::remove_file(dir.join("dot.png")).unwrap();
    let content = if format == Format::Docx {
        "word/document.xml"
    } else {
        "content.xml"
    };
    edit_part(&path, content, |xml| {
        xml.replace("<w:r><w:t", &format!("<w:r>{NOISE}<w:t"))
            .replace("Body text", "Body  \u{200b}text")
    });
    let content = part(&path, content);
    assert!(content.contains("Body  \u{200b}text"), "{content}");
    assert_eq!(content.contains("Papyrus"), format == Format::Docx);
    path
}

/// Tidies a messy document; the folders are returned so they live as long as the caller.
async fn tidy(format: Format, settings: Settings) -> (TempDir, TempDir, Sidecars, PathBuf) {
    let (bin, sidecars) = common::sidecars(&[Tool::Pandoc]);
    let dir = tempfile::tempdir().unwrap();
    let input = messy(&sidecars, dir.path(), format);
    let options = OptionValues::default();
    let job = jobs::run(sidecars.clone(), "doc.tidy", &[&input], options, settings)
        .await
        .remove(0);
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let output = job.output.unwrap().files.remove(0);
    assert_eq!(output, dir.path().join(format!("doc-tidy.{}", format.id())));
    (bin, dir, sidecars, output)
}

fn assert_structure_kept(sidecars: &Sidecars, output: &Path, format: Format) {
    let output = output.to_str().unwrap();
    let args = [
        "-f",
        format.id(),
        "-t",
        "html",
        "-s",
        "--embed-resources",
        output,
    ];
    let html = pandoc(sidecars, &args);
    let kept = [
        "<h1",
        "Body text with a note.",
        "role=\"doc-noteref\"",
        "The note text.",
        "<li>apple</li>",
        "<table",
        "Pear",
        "src=\"data:image/png;base64,",
    ];
    for text in kept {
        assert!(html.contains(text), "lost {text}: {html}");
    }
    assert!(!html.contains('\u{200b}'), "{html}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn messy_docx_keeps_structure_and_loses_noise() {
    let (_bin, _dir, sidecars, output) = tidy(Format::Docx, Settings::default()).await;
    assert_structure_kept(&sidecars, &output, Format::Docx);
    let document = part(&output, "word/document.xml");
    for noise in ["Papyrus", "w:color", "w:shd"] {
        assert!(!document.contains(noise), "kept {noise}: {document}");
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn docx_uses_the_clean_paste_font() {
    let settings = Settings {
        clean_font: Some("Georgia".into()),
        ..Settings::default()
    };
    let (_bin, _dir, sidecars, output) = tidy(Format::Docx, settings).await;
    assert_structure_kept(&sidecars, &output, Format::Docx);
    let styles = part(&output, "word/styles.xml");
    assert!(styles.contains("w:ascii=\"Georgia\""), "{styles}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn odt_keeps_structure_and_uses_the_clean_paste_font() {
    let settings = Settings {
        clean_font: Some("Georgia".into()),
        ..Settings::default()
    };
    let (_bin, _dir, sidecars, output) = tidy(Format::Odt, settings).await;
    assert_structure_kept(&sidecars, &output, Format::Odt);
    let styles = part(&output, "styles.xml");
    assert!(styles.contains("Georgia"), "{styles}");
}
