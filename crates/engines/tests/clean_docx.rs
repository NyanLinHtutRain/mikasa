mod common;
use mikasa_core::detect::inspect;
use mikasa_core::jobs::{Job, JobEvents, JobRunner, JobStatus};
use mikasa_core::operations::{OptionValues, Registry};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Tool;
use mikasa_engines::pandoc::CleanDocx;
use std::fs;
use std::io::Read;
use std::sync::Arc;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
struct Finished(UnboundedSender<Job>);
impl JobEvents for Finished {
    fn job_updated(&self, job: &Job) {
        if matches!(job.status, JobStatus::Done | JobStatus::Failed) {
            let _ = self.0.send(job.clone());
        }
    }
}
fn part(docx: &std::path::Path, name: &str) -> String {
    let mut archive = zip::ZipArchive::new(fs::File::open(docx).unwrap()).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn html_table_becomes_a_bordered_word_table_next_to_the_staged_file() {
    let (_dir, sidecars) = common::sidecars(&[Tool::Pandoc]);
    let work = tempfile::tempdir().unwrap();
    let input = work.path().join("Clean Paste.html");
    fs::write(
        &input,
        "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>1</td><td>2</td></tr></tbody></table>",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let (sender, mut finished) = unbounded_channel();
    let runner = JobRunner::new(
        Arc::new(Registry::default()),
        Arc::new(Finished(sender)),
        Arc::new(sidecars),
        1,
    );
    for _ in 0..2 {
        runner
            .start_with(
                Arc::new(CleanDocx::new()),
                vec![inspect(&input)],
                OptionValues::default(),
                Arc::new(Settings::default()),
                Some(out.path().to_path_buf()),
            )
            .unwrap();
    }
    let jobs = [
        finished.recv().await.unwrap(),
        finished.recv().await.unwrap(),
    ];
    assert!(
        jobs.iter().all(|job| job.status == JobStatus::Done),
        "{jobs:?}"
    );
    let first = out.path().join("Clean Paste.docx");
    assert!(first.exists());
    assert!(out.path().join("Clean Paste (2).docx").exists());
    assert!(part(&first, "word/document.xml").contains("<w:tbl>"));
    assert!(part(&first, "word/styles.xml").contains("<w:tblBorders>"));
    assert!(input.exists());
}
