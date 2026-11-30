mod common;
#[path = "common/jobs.rs"]
mod jobs;

use image::{Rgb, RgbImage};
use mikasa_core::detect::inspect;
use mikasa_core::jobs::{Job, JobEvents, JobRunner, JobStatus};
use mikasa_core::operations::{OptionValue, OptionValues, Registry};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

struct Setup {
    _bin: TempDir,
    sidecars: Sidecars,
    dir: TempDir,
}

fn setup() -> Setup {
    let (bin, sidecars) = common::sidecars(&[Tool::Mutool, Tool::Gs]);
    Setup {
        _bin: bin,
        sidecars,
        dir: tempfile::tempdir().unwrap(),
    }
}

impl Setup {
    /// A one-page PDF reading "Page 1" over a noisy 1200 by 600 photo.
    fn photo_pdf(&self) -> PathBuf {
        let photo = RgbImage::from_fn(1200, 600, |x, y| {
            let noise = (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729) ^ (x * y)) % 64;
            Rgb([
                (x / 5 + noise) as u8,
                (y / 3 + noise) as u8,
                (noise * 3) as u8,
            ])
        });
        photo.save(self.path("photo.png")).unwrap();
        let content = "%%MediaBox 0 0 200 100\n%%Font F1 Helvetica\n%%Image Im0 photo.png\nq 200 0 0 100 0 0 cm /Im0 Do Q\nBT /F1 24 Tf 20 40 Td (Page 1) Tj ET\n";
        fs::write(self.path("page.txt"), content).unwrap();
        self.mutool(&["create", "-o", "doc.pdf", "page.txt"]);
        self.path("doc.pdf")
    }

    fn mutool(&self, args: &[&str]) -> String {
        let output = Command::new(self.sidecars.path(Tool::Mutool))
            .args(args)
            .current_dir(self.dir.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "mutool {args:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn text(&self, pdf: &Path) -> String {
        self.mutool(&["draw", "-F", "txt", pdf.to_str().unwrap()])
    }

    async fn run(&self, operation: &str, input: &Path, options: OptionValues) -> Job {
        let sidecars = self.sidecars.clone();
        let settings = Settings::default();
        let mut jobs = jobs::run(sidecars, operation, &[input], options, settings).await;
        let job = jobs.remove(0);
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
        job
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).unwrap().len()
}

fn target(bytes: u64) -> OptionValues {
    let mut options = OptionValues::default();
    options.insert("compressMode", OptionValue::Text("target".into()));
    options.insert("targetSize", OptionValue::Bytes(bytes));
    options
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn compress_presets_shrink_images_and_keep_text() {
    let setup = setup();
    let pdf = setup.photo_pdf();
    let mut sizes = Vec::new();
    for preset in ["high", "balanced", "small"] {
        let mut options = OptionValues::default();
        options.insert("preset", OptionValue::Text(preset.into()));
        let job = setup.run("pdf.compress", &pdf, options).await;
        let output = job.output.unwrap();
        assert_eq!(output.text, None);
        let compressed = &output.files[0];
        assert!(setup.text(compressed).contains("Page 1"));
        sizes.push(size(compressed));
        fs::remove_file(compressed).unwrap();
    }
    assert!(sizes[0] < size(&pdf), "{sizes:?}");
    assert!(sizes[1] < sizes[0] && sizes[2] < sizes[1], "{sizes:?}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn compress_target_size_fits_or_reports_the_size_reached() {
    let setup = setup();
    let pdf = setup.photo_pdf();
    let job = setup.run("pdf.compress", &pdf, target(100 * 1024)).await;
    let output = job.output.unwrap();
    assert_eq!(output.files, [setup.path("doc-compressed.pdf")]);
    assert!(size(&output.files[0]) <= 100 * 1024);
    assert!(size(&output.files[0]) > 30 * 1024, "kept too little");
    assert_eq!(output.text, None);
    assert!(setup.text(&output.files[0]).contains("Page 1"));
    let job = setup.run("pdf.compress", &pdf, target(1024)).await;
    let output = job.output.unwrap();
    let note = output.text.unwrap();
    assert!(
        note.starts_with("The smallest doc.pdf could get is"),
        "{note}"
    );
    assert!(setup.text(&output.files[0]).contains("Page 1"));
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn pdfa_declares_pdfa_2b_with_an_output_intent() {
    let setup = setup();
    let pdf = setup.photo_pdf();
    let job = setup
        .run("convert.pdfa", &pdf, OptionValues::default())
        .await;
    let archived = job.output.unwrap().files.remove(0);
    assert_eq!(archived, setup.path("doc (2).pdf"));
    let path = archived.to_str().unwrap();
    let metadata = setup.mutool(&["show", "-b", path, "trailer/Root/Metadata"]);
    assert!(metadata.contains("pdfaid:part='2'"), "{metadata}");
    assert!(metadata.contains("pdfaid:conformance='B'"), "{metadata}");
    let intent = setup.mutool(&["show", path, "trailer/Root/OutputIntents/1/S"]);
    assert!(intent.contains("GTS_PDFA1"), "{intent}");
    assert!(setup.text(&archived).contains("Page 1"));
}

struct Forward(UnboundedSender<Job>);

impl JobEvents for Forward {
    fn job_updated(&self, job: &Job) {
        let _ = self.0.send(job.clone());
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn protected_pdfs_ask_for_the_password_until_it_works() {
    let setup = setup();
    setup.photo_pdf();
    let locked = setup.path("locked.pdf");
    let args = [
        "clean",
        "-E",
        "aes-256",
        "-U",
        "secret",
        "-O",
        "owner",
        "doc.pdf",
        "locked.pdf",
    ];
    setup.mutool(&args);
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    let (sender, mut events) = unbounded_channel();
    let runner = JobRunner::new(
        Arc::new(registry),
        Arc::new(Forward(sender)),
        Arc::new(setup.sidecars.clone()),
        1,
    );
    let settings = Arc::new(Settings::default());
    let files = vec![inspect(&locked)];
    let ids = runner.start(
        "pdf.compress",
        files,
        OptionValues::default(),
        settings,
        None,
    );
    let id = ids.unwrap()[0];
    let mut answers = ["wrong", "secret"].into_iter();
    let mut prompts = Vec::new();
    let job = loop {
        let job = events.recv().await.unwrap();
        match job.status {
            JobStatus::WaitingForPassword if prompts.last() != job.password_prompt.as_ref() => {
                prompts.extend(job.password_prompt.clone());
                runner.answer_password(id, answers.next().unwrap().into());
            }
            JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled => break job,
            _ => {}
        }
    };
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    assert_eq!(prompts.len(), 2, "{prompts:?}");
    let compressed = &job.output.unwrap().files[0];
    assert!(setup.text(compressed).contains("Page 1"));
}
