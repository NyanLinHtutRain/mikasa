mod common;
#[path = "common/jobs.rs"]
mod jobs;
use image::{Rgb, RgbImage};
use mikasa_core::catalog::Format;
use mikasa_core::jobs::{Job, JobStatus};
use mikasa_core::operations::OptionValues;
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

const TEXT_PAGE: &str = "%%MediaBox 0 0 300 300\n%%Font F1 Helvetica\n%%Font F2 Helvetica-Bold\n\
BT /F2 28 Tf 20 260 Td (Big Title) Tj ET\n\
BT /F1 12 Tf 20 220 Td (First paragraph of text.) Tj ET\n\
BT /F1 12 Tf 20 206 Td (It goes on for a second line.) Tj ET\n\
BT /F1 12 Tf 20 170 Td (\\225 apple) Tj ET\n\
BT /F1 12 Tf 20 156 Td (\\225 banana) Tj ET\n\
%%Image I1 dot.png\nq 40 0 0 40 20 40 cm /I1 Do Q\n";
const SECOND_PAGE: &str = "%%MediaBox 0 0 300 300\n%%Font F1 Helvetica\n\
BT /F1 12 Tf 20 260 Td (Text on the second page.) Tj ET\n";
const IMAGE_PAGE: &str =
    "%%MediaBox 0 0 300 300\n%%Image I1 dot.png\nq 200 0 0 200 50 50 cm /I1 Do Q\n";

struct Setup {
    _bin: TempDir,
    sidecars: Sidecars,
    dir: TempDir,
}

fn setup() -> Setup {
    let (bin, sidecars) = common::sidecars(&[Tool::Mutool, Tool::Pandoc]);
    let dir = tempfile::tempdir().unwrap();
    RgbImage::from_pixel(8, 8, Rgb([255, 0, 0]))
        .save(dir.path().join("dot.png"))
        .unwrap();
    Setup {
        _bin: bin,
        sidecars,
        dir,
    }
}

impl Setup {
    /// `doc.pdf` with one page per mutool page description in `pages`.
    fn pdf(&self, pages: &[&str]) -> PathBuf {
        let mut args = vec!["create".to_string(), "-o".into(), "doc.pdf".into()];
        for (index, page) in pages.iter().enumerate() {
            let name = format!("p{index}.txt");
            fs::write(self.dir.path().join(&name), page).unwrap();
            args.push(name);
        }
        let status = Command::new(self.sidecars.path(Tool::Mutool))
            .args(&args)
            .current_dir(self.dir.path())
            .status()
            .unwrap();
        assert!(status.success());
        fs::remove_file(self.dir.path().join("dot.png")).unwrap();
        self.dir.path().join("doc.pdf")
    }

    async fn convert(&self, to: Format, input: &Path) -> Job {
        let operation = format!("convert.{}", to.id());
        let (options, settings) = (OptionValues::default(), Settings::default());
        let sidecars = self.sidecars.clone();
        jobs::run(sidecars, &operation, &[input], options, settings)
            .await
            .remove(0)
    }

    fn output(&self, job: Job, to: Format) -> PathBuf {
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
        let files = job.output.unwrap().files;
        let expected = self.dir.path().join(format!("doc.{}", to.extensions()[0]));
        assert_eq!(files, std::slice::from_ref(&expected));
        expected
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn text_pdf_becomes_markdown_with_headings_lists_and_images() {
    let setup = setup();
    let input = setup.pdf(&[TEXT_PAGE, SECOND_PAGE]);
    let job = setup.convert(Format::Markdown, &input).await;
    let markdown = fs::read_to_string(setup.output(job, Format::Markdown)).unwrap();
    let expected = "# Big Title\n\nFirst paragraph of text. It goes on for a second line.\n\n\
- apple\n- banana\n\n![](data:image/png;base64,";
    assert!(markdown.starts_with(expected), "{markdown}");
    assert!(
        markdown.ends_with(")\n\nText on the second page.\n"),
        "{markdown}"
    );
    assert!(!markdown.contains('<'), "{markdown}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn text_pdf_becomes_epub_with_headings_lists_and_images() {
    let setup = setup();
    let input = setup.pdf(&[TEXT_PAGE, SECOND_PAGE]);
    let job = setup.convert(Format::Epub, &input).await;
    let epub = setup.output(job, Format::Epub);
    let output = Command::new(setup.sidecars.path(Tool::Pandoc))
        .args(["-f", "epub", "-t", "html", "--embed-resources", "-s"])
        .arg(&epub)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let html = String::from_utf8(output.stdout).unwrap();
    for part in [
        ">Big Title</h1>",
        "<p>First paragraph of text. It goes on for a second line.</p>",
        "<li>apple</li>",
        "<li>banana</li>",
        "src=\"data:image/png;base64,",
        "<p>Text on the second page.</p>",
    ] {
        assert!(html.contains(part), "lost {part}: {html}");
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn image_only_pdf_explains_it_has_no_text() {
    let setup = setup();
    let input = setup.pdf(&[IMAGE_PAGE]);
    for to in [Format::Markdown, Format::Epub] {
        let job = setup.convert(to, &input).await;
        assert_eq!(job.status, JobStatus::Failed, "{to:?}");
        let message = job.error.unwrap().message;
        assert!(message.contains("no text"), "{message}");
    }
    let names: Vec<_> = fs::read_dir(setup.dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| !name.to_string_lossy().ends_with(".txt"))
        .collect();
    assert_eq!(names, ["doc.pdf"]);
}
