mod common;
#[path = "mupdf/merge_split.rs"]
mod merge_split;
#[path = "mupdf/metadata.rs"]
mod metadata;
#[path = "mupdf/passwords.rs"]
mod passwords;

use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::{Job, JobEvents, JobId, JobRunner, JobStatus};
use mikasa_core::operations::{OptionValue, OptionValues, Registry};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use mikasa_engines::mupdf;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_util::sync::CancellationToken;

struct Forward(UnboundedSender<Job>);

impl JobEvents for Forward {
    fn job_updated(&self, job: &Job) {
        let _ = self.0.send(job.clone());
    }
}

struct Setup {
    _bin: TempDir,
    sidecars: Sidecars,
    runner: JobRunner,
    events: UnboundedReceiver<Job>,
    dir: TempDir,
}

fn setup() -> Setup {
    let (bin, sidecars) = common::sidecars(&[Tool::Mutool]);
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    let (sender, events) = unbounded_channel();
    let runner = JobRunner::new(
        Arc::new(registry),
        Arc::new(Forward(sender)),
        Arc::new(sidecars.clone()),
        1,
    );
    Setup {
        _bin: bin,
        sidecars,
        runner,
        events,
        dir: tempfile::tempdir().unwrap(),
    }
}

impl Setup {
    /// A PDF of `pages` 200 by 100 point pages, each reading "Page <n>".
    fn pdf(&self, pages: u32) -> PathBuf {
        let mut args = vec!["create".to_string(), "-o".into(), "doc.pdf".into()];
        for page in 1..=pages {
            let name = format!("p{page}.txt");
            let content = format!(
                "%%MediaBox 0 0 200 100\n%%Font F1 Helvetica\nBT /F1 24 Tf 20 40 Td (Page {page}) Tj ET\n"
            );
            fs::write(self.dir.path().join(&name), content).unwrap();
            args.push(name);
        }
        self.mutool(&args);
        self.dir.path().join("doc.pdf")
    }

    /// A copy of `pdf` that opens only with `password`.
    fn lock(&self, pdf: &Path, password: &str) -> PathBuf {
        let locked = self.dir.path().join("locked.pdf");
        let args = ["clean", "-E", "aes-256", "-U", password, "-O", "owner"];
        let mut args: Vec<String> = args.map(String::from).to_vec();
        args.extend([pdf.display().to_string(), locked.display().to_string()]);
        self.mutool(&args);
        locked
    }

    fn mutool(&self, args: &[String]) {
        let status = Command::new(self.sidecars.path(Tool::Mutool))
            .args(args)
            .current_dir(self.dir.path())
            .status()
            .unwrap();
        assert!(status.success(), "mutool {args:?}");
    }

    fn mutool_output(&self, args: &[&str]) -> String {
        let output = Command::new(self.sidecars.path(Tool::Mutool))
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "mutool {args:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// The text and the `/Rotate` value of each page of `pdf`.
    fn pages(&self, pdf: &Path) -> Vec<(String, u32)> {
        let pdf = pdf.to_str().unwrap();
        let rotations = self.mutool_output(&["pages", pdf]);
        let rotations = rotations.lines().filter_map(|line| {
            let value = line.trim().strip_prefix("<Rotate v=\"")?;
            value.trim_end_matches("\" />").parse::<u32>().ok()
        });
        let text = self.mutool_output(&["draw", "-F", "txt", pdf]);
        let text = text
            .split("Page ")
            .skip(1)
            .map(|page| format!("Page {}", page.trim()));
        text.zip(rotations).collect()
    }

    fn start(&self, to: Format, input: &Path, options: OptionValues) -> JobId {
        self.start_operation(&format!("convert.{}", to.id()), input, options)
    }

    fn start_operation(&self, operation: &str, input: &Path, options: OptionValues) -> JobId {
        let settings = Arc::new(Settings::default());
        let mut ids = self
            .runner
            .start(operation, vec![inspect(input)], options, settings, None)
            .unwrap();
        ids.remove(0)
    }

    /// The next update with `status`, or a terminal one.
    async fn next(&mut self, status: JobStatus) -> Job {
        loop {
            let job = self.events.recv().await.unwrap();
            let terminal = matches!(
                job.status,
                JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled
            );
            if job.status == status || terminal {
                return job;
            }
        }
    }

    async fn convert(&mut self, to: Format, input: &Path, options: OptionValues) -> Vec<PathBuf> {
        self.start(to, input, options);
        let job = self.next(JobStatus::Done).await;
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
        job.output.unwrap().files
    }

    async fn organize(&mut self, pdf: &Path, pages: serde_json::Value) -> PathBuf {
        self.start_operation("pdf.organize", pdf, page_edit(pages));
        let job = self.next(JobStatus::Done).await;
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
        job.output.unwrap().files.remove(0)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
}

fn options(entries: &[(&str, &str)]) -> OptionValues {
    let mut options = OptionValues::default();
    for (key, value) in entries {
        options.insert(*key, OptionValue::Text((*value).into()));
    }
    options
}

fn dimensions(path: &Path) -> (u32, u32) {
    image::image_dimensions(path).unwrap()
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn png_has_one_image_per_page_at_the_chosen_resolution() {
    let mut setup = setup();
    let pdf = setup.pdf(3);
    let files = setup
        .convert(Format::Png, &pdf, options(&[("dpi", "72")]))
        .await;
    let expected = ["doc-page1.png", "doc-page2.png", "doc-page3.png"].map(|n| setup.path(n));
    assert_eq!(files, expected);
    for file in &files {
        assert_eq!(inspect(file).format, Some(Format::Png));
        assert_eq!(dimensions(file), (200, 100));
    }
    let files = setup
        .convert(Format::Png, &pdf, options(&[("pages", "1")]))
        .await;
    assert_eq!(files, [setup.path("doc.png")]);
    assert_eq!(dimensions(&files[0]), (834, 417));
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn jpg_renders_only_the_page_range() {
    let mut setup = setup();
    let pdf = setup.pdf(3);
    let chosen = options(&[("dpi", "150"), ("pages", "2-end")]);
    let files = setup.convert(Format::Jpg, &pdf, chosen).await;
    assert_eq!(
        files,
        ["doc-page2.jpg", "doc-page3.jpg"].map(|n| setup.path(n))
    );
    for file in &files {
        assert_eq!(inspect(file).format, Some(Format::Jpg));
        assert_eq!(dimensions(file), (417, 209));
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn svg_has_one_file_per_page() {
    let mut setup = setup();
    let pdf = setup.pdf(2);
    let files = setup
        .convert(Format::Svg, &pdf, OptionValues::default())
        .await;
    assert_eq!(
        files,
        ["doc-page1.svg", "doc-page2.svg"].map(|n| setup.path(n))
    );
    for file in &files {
        assert!(fs::read_to_string(file).unwrap().contains("<svg"));
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn txt_has_the_text_of_every_page() {
    let mut setup = setup();
    let pdf = setup.pdf(3);
    let files = setup
        .convert(Format::Txt, &pdf, OptionValues::default())
        .await;
    assert_eq!(files, [setup.path("doc.txt")]);
    let text = fs::read_to_string(&files[0]).unwrap();
    for page in ["Page 1", "Page 2", "Page 3"] {
        assert!(text.contains(page), "{text}");
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn protected_pdf_asks_again_until_the_password_is_right() {
    let mut setup = setup();
    let pdf = setup.pdf(2);
    let locked = setup.lock(&pdf, "secret");
    let id = setup.start(Format::Txt, &locked, OptionValues::default());
    let asked = setup.next(JobStatus::WaitingForPassword).await;
    let required = OpError::PasswordRequired.message();
    assert_eq!(asked.password_prompt.as_deref(), Some(required.as_str()));
    setup.runner.answer_password(id, "wrong".into());
    let asked = setup.next(JobStatus::WaitingForPassword).await;
    let wrong = OpError::WrongPassword.message();
    assert_eq!(asked.password_prompt.as_deref(), Some(wrong.as_str()));
    setup.runner.answer_password(id, "secret".into());
    let done = setup.next(JobStatus::Done).await;
    assert_eq!(done.status, JobStatus::Done, "{:?}", done.error);
    let text = fs::read_to_string(&done.output.unwrap().files[0]).unwrap();
    assert!(text.contains("Page 2"), "{text}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn thumbnail_fits_the_box_and_counts_pages() {
    let setup = setup();
    let pdf = setup.pdf(3);
    let cancel = CancellationToken::new();
    let count = mupdf::page_count(&setup.sidecars, &pdf, &cancel).await;
    assert_eq!(count.unwrap(), 3);
    let output = setup.path("thumb.png");
    mupdf::thumbnail(&setup.sidecars, &pdf, 2, 64, &output, &cancel)
        .await
        .unwrap();
    assert_eq!(dimensions(&output), (64, 32));
    let locked = setup.lock(&pdf, "secret");
    let count = mupdf::page_count(&setup.sidecars, &locked, &cancel).await;
    assert!(matches!(count, Err(OpError::PasswordRequired)));
}

fn page_edit(pages: serde_json::Value) -> OptionValues {
    let mut options = OptionValues::default();
    options.insert("edit", OptionValue::Edit(json!({ "pages": pages })));
    options
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn organize_reorders_rotates_and_drops_pages() {
    let mut setup = setup();
    let pdf = setup.pdf(3);
    let pages = json!([{ "page": 3, "rotate": 90 }, { "page": 1, "rotate": 0 }]);
    let organized = setup.organize(&pdf, pages).await;
    assert_eq!(organized, setup.path("doc-organized.pdf"));
    let expected = [("Page 3".to_string(), 90), ("Page 1".to_string(), 0)];
    assert_eq!(setup.pages(&organized), expected);
    let pages = json!([{ "page": 1, "rotate": 270 }]);
    let again = setup.organize(&organized, pages).await;
    assert_eq!(setup.pages(&again), [("Page 3".to_string(), 0)]);
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn organize_opens_protected_pdfs_with_the_password() {
    let mut setup = setup();
    let pdf = setup.pdf(2);
    let locked = setup.lock(&pdf, "secret");
    let pages = json!([{ "page": 2, "rotate": 180 }]);
    let id = setup.start_operation("pdf.organize", &locked, page_edit(pages));
    setup.next(JobStatus::WaitingForPassword).await;
    setup.runner.answer_password(id, "secret".into());
    let job = setup.next(JobStatus::Done).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let output = &job.output.unwrap().files[0];
    let opened = setup.mutool_output(&[
        "draw",
        "-p",
        "secret",
        "-F",
        "txt",
        output.to_str().unwrap(),
    ]);
    assert!(
        opened.contains("Page 2") && !opened.contains("Page 1"),
        "{opened}"
    );
}
