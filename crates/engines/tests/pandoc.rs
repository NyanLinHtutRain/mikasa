mod common;
#[path = "common/jobs.rs"]
mod jobs;

use image::{Rgb, RgbImage};
use mikasa_core::catalog::Format;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use mikasa_engines::pandoc;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tokio_util::sync::CancellationToken;

const SOURCE: &str = "# Heading One\n\n- apple\n- banana\n\n| Name | Qty |\n|------|-----|\n| Pear | 3 |\n\n![dot](dot.png)\n";
const OUTPUTS: [Format; 6] = [
    Format::Docx,
    Format::Odt,
    Format::Markdown,
    Format::Txt,
    Format::Html,
    Format::Epub,
];

#[tokio::test]
#[ignore = "needs sidecars"]
async fn rtf_becomes_html() {
    let (_dir, sidecars) = common::sidecars(&[Tool::Pandoc]);
    let rtf = r"{\rtf1\ansi{\fonttbl\f0 Helvetica;}{\colortbl;\red255\green0\blue0;}\f0\cf1 Hello {\b bold}\par Next\par}";
    let html = pandoc::rtf_to_html(&sidecars, rtf, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        html.trim(),
        "<p>Hello <strong>bold</strong></p>\n<p>Next</p>"
    );
}

fn pandoc(sidecars: &Sidecars, args: &[&str]) -> String {
    let output = Command::new(sidecars.path(Tool::Pandoc))
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Writes a document with a heading, a list, a table and an image as `doc.<from>` in `dir`.
fn document(sidecars: &Sidecars, dir: &Path, from: Format) -> PathBuf {
    RgbImage::from_pixel(4, 4, Rgb([255, 0, 0]))
        .save(dir.join("dot.png"))
        .unwrap();
    let source = dir.join("source.md");
    fs::write(&source, SOURCE).unwrap();
    let path = dir.join(format!("doc.{}", from.extensions()[0]));
    let source = source.to_str().unwrap();
    let build = |to: &str, output: &Path| {
        let (output, resources) = (output.to_str().unwrap(), dir.to_str().unwrap());
        let args = ["-s", "--resource-path", resources, "-f", "gfm", "-t", to];
        pandoc(sidecars, &[&args[..], &["-o", output, source]].concat());
    };
    match from {
        Format::Markdown => fs::copy(dir.join("source.md"), &path).map(drop).unwrap(),
        Format::Txt => fs::write(&path, "Heading One\n\napple\nbanana\n\nPear 3\n").unwrap(),
        Format::Rtfd => {
            fs::create_dir(&path).unwrap();
            let text = path.join("TXT.rtf");
            fs::write(source, SOURCE.replace("![dot](dot.png)", "")).unwrap();
            build("rtf", &text);
            let rtf = fs::read_to_string(&text).unwrap();
            let end = rtf.rfind('}').unwrap();
            let attachment = "{{\\NeXTGraphic Attachment.png \\width80 \\height80\n}\\'ac}";
            fs::write(&text, format!("{}{attachment}{}", &rtf[..end], &rtf[end..])).unwrap();
            fs::rename(dir.join("dot.png"), path.join("Attachment.png")).unwrap();
        }
        _ => build(from.id(), &path),
    }
    fs::remove_file(dir.join("source.md")).unwrap();
    path
}

/// The output read back by pandoc as standalone HTML with its images embedded.
fn read_back(sidecars: &Sidecars, output: &Path, to: Format) -> String {
    let from = match to {
        Format::Markdown => "gfm",
        _ => to.id(),
    };
    let output = output.to_str().unwrap();
    let args = ["-f", from, "-t", "html", "-s", "--embed-resources", output];
    pandoc(sidecars, &args)
}

async fn converts_to_every_output(from: Format) {
    let (_bin, sidecars) = common::sidecars(&[Tool::Pandoc]);
    for to in OUTPUTS.into_iter().filter(|to| *to != from) {
        let dir = tempfile::tempdir().unwrap();
        let input = document(&sidecars, dir.path(), from);
        let operation = format!("convert.{}", to.id());
        let options = OptionValues::default();
        let settings = Settings::default();
        let job = jobs::run(sidecars.clone(), &operation, &[&input], options, settings)
            .await
            .remove(0);
        assert_eq!(
            job.status,
            JobStatus::Done,
            "{from:?} to {to:?}: {:?}",
            job.error
        );
        let output = job.output.unwrap().files.remove(0);
        assert_eq!(
            output,
            dir.path().join(format!("doc.{}", to.extensions()[0]))
        );
        let content = match to {
            Format::Txt => fs::read_to_string(&output).unwrap(),
            _ => read_back(&sidecars, &output, to),
        };
        for text in ["Heading One", "apple", "banana", "Pear"] {
            assert!(
                content.contains(text),
                "{from:?} to {to:?} lost {text}: {content}"
            );
        }
        if from == Format::Txt || to == Format::Txt {
            continue;
        }
        for structure in ["<h1", "<li", "<table", "src=\"data:image/png;base64,"] {
            assert!(
                content.contains(structure),
                "{from:?} to {to:?} lost {structure}: {content}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn docx_converts_to_every_output() {
    converts_to_every_output(Format::Docx).await;
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn odt_converts_to_every_output() {
    converts_to_every_output(Format::Odt).await;
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn rtf_converts_to_every_output() {
    converts_to_every_output(Format::Rtf).await;
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "needs sidecars"]
async fn rtfd_converts_to_every_output() {
    converts_to_every_output(Format::Rtfd).await;
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn markdown_converts_to_every_output() {
    converts_to_every_output(Format::Markdown).await;
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn txt_converts_to_every_output() {
    converts_to_every_output(Format::Txt).await;
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn html_converts_to_every_output() {
    converts_to_every_output(Format::Html).await;
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn epub_converts_to_every_output() {
    converts_to_every_output(Format::Epub).await;
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn commonmark_flavor_writes_tables_as_html() {
    let dir = tempfile::tempdir().unwrap();
    let (_bin, sidecars) = common::sidecars(&[Tool::Pandoc]);
    let input = document(&sidecars, dir.path(), Format::Docx);
    let mut options = OptionValues::default();
    options.insert("flavor", OptionValue::Text("commonmark".into()));
    let settings = Settings::default();
    let job = jobs::run(sidecars, "convert.md", &[&input], options, settings)
        .await
        .remove(0);
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let markdown = fs::read_to_string(&job.output.unwrap().files[0]).unwrap();
    assert!(markdown.contains("# Heading One"), "{markdown}");
    assert!(markdown.contains("<table"), "{markdown}");
    assert!(!markdown.contains("|------"), "{markdown}");
}
