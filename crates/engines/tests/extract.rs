#[path = "common/jobs.rs"]
mod jobs;

use flate2::Compression;
use flate2::write::GzEncoder;
use mikasa_core::detect::inspect;
use mikasa_core::jobs::{Job, JobEvents, JobRunner, JobStatus};
use mikasa_core::operations::{OptionValues, Registry};
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::Sidecars;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use zip::ZipWriter;
use zip::unstable::write::FileOptionsExt;
use zip::write::SimpleFileOptions;

const README: &[u8] = b"hello from the archive\n";

async fn extract(archive: &Path) -> Job {
    let sidecars = Sidecars::new(archive.parent().unwrap().to_path_buf());
    let options = OptionValues::default();
    let settings = Settings::default();
    let mut jobs = jobs::run(sidecars, "archive.extract", &[archive], options, settings).await;
    jobs.remove(0)
}

fn output(job: &Job) -> PathBuf {
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    job.output.as_ref().unwrap().files[0].clone()
}

/// Every file under `root` with its contents, as `a/b.txt` paths in sorted order.
fn files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let name = path.strip_prefix(root).unwrap().to_string_lossy();
                found.push((name.replace('\\', "/"), fs::read(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

fn zip(path: &Path, entries: &[(&str, &[u8])], options: SimpleFileOptions) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, data) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

fn tar(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        builder.append_data(&mut header, name, *data).unwrap();
    }
    builder.into_inner().unwrap()
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(data);
    crc.sum()
}

/// A RAR 4 archive with stored (uncompressed) files, built by hand since no RAR writer exists.
fn rar(entries: &[(&str, &[u8])]) -> Vec<u8> {
    fn block(out: &mut Vec<u8>, kind: u8, flags: u16, body: &[u8]) {
        let mut header = vec![kind];
        header.extend(flags.to_le_bytes());
        header.extend((7 + body.len() as u16).to_le_bytes());
        header.extend(body);
        out.extend((crc32(&header) as u16).to_le_bytes());
        out.extend(header);
    }
    let mut out = b"Rar!\x1a\x07\x00".to_vec();
    block(&mut out, 0x73, 0, &[0; 6]);
    for (name, data) in entries {
        let size = (data.len() as u32).to_le_bytes();
        let mut body = [size, size].concat();
        body.push(3);
        body.extend(crc32(data).to_le_bytes());
        body.extend(0x5a21_0000u32.to_le_bytes());
        body.extend([20, 0x30]);
        body.extend((name.len() as u16).to_le_bytes());
        body.extend(0o100644u32.to_le_bytes());
        body.extend(name.as_bytes());
        block(&mut out, 0x74, 0x8000, &body);
        out.extend(*data);
    }
    block(&mut out, 0x7b, 0, &[]);
    out
}

#[tokio::test]
async fn every_format_extracts_into_a_folder_named_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let entries: [(&str, &[u8]); 2] = [("docs/readme.txt", README), ("top.txt", b"top\n")];
    let expected: Vec<(String, Vec<u8>)> = entries
        .iter()
        .map(|(name, data)| (name.to_string(), data.to_vec()))
        .collect();
    let path = |name: &str| dir.path().join(name);
    zip(&path("a.zip"), &entries, SimpleFileOptions::default());
    fs::write(path("b.tar"), tar(&entries)).unwrap();
    fs::write(path("c.tar.gz"), gzip(&tar(&entries))).unwrap();
    fs::write(path("d.tgz"), gzip(&tar(&entries))).unwrap();
    fs::write(path("e.rar"), rar(&entries)).unwrap();
    for (archive, folder) in [
        ("a.zip", "a"),
        ("b.tar", "b"),
        ("c.tar.gz", "c"),
        ("d.tgz", "d"),
        ("e.rar", "e"),
    ] {
        let extracted = output(&extract(&path(archive)).await);
        assert_eq!(extracted, path(folder));
        assert_eq!(files(&extracted), expected, "{archive}");
    }
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/archive");
    fs::copy(fixture.join("sample.7z"), path("f.7z")).unwrap();
    let extracted = output(&extract(&path("f.7z")).await);
    let seven: Vec<(String, Vec<u8>)> = vec![
        ("docs/readme.txt".into(), b"hello from 7z\n".to_vec()),
        ("top.txt".into(), b"top\n".to_vec()),
    ];
    assert_eq!(files(&extracted), seven);
}

#[tokio::test]
async fn gz_holds_one_file_named_like_its_folder_and_conflicts_are_numbered() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("notes.txt.gz");
    fs::write(&archive, gzip(README)).unwrap();
    let first = output(&extract(&archive).await);
    assert_eq!(files(&first), [("notes.txt".into(), README.to_vec())]);
    let second = output(&extract(&archive).await);
    assert_eq!(second, dir.path().join("notes.txt (2)"));
}

#[tokio::test]
async fn traversal_and_absolute_entries_stop_the_job_and_write_nothing() {
    for name in ["../evil.txt", "/evil.txt"] {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("inner");
        fs::create_dir(&inner).unwrap();
        let archive = inner.join("bad.zip");
        let entries: [(&str, &[u8]); 2] = [("fine.txt", README), (name, b"evil")];
        zip(&archive, &entries, SimpleFileOptions::default());
        let job = extract(&archive).await;
        assert_eq!(job.status, JobStatus::Failed, "{name}");
        assert_eq!(job.error.unwrap().code, "invalidOptions");
        assert!(!dir.path().join("evil.txt").exists());
        let left: Vec<_> = fs::read_dir(&inner).unwrap().collect();
        assert_eq!(left.len(), 1, "only the archive remains");
    }
}

struct Forward(UnboundedSender<Job>);

impl JobEvents for Forward {
    fn job_updated(&self, job: &Job) {
        let _ = self.0.send(job.clone());
    }
}

/// Starts extracting `archive` and hands back the runner, the job id and its updates.
fn start(archive: &Path) -> (JobRunner, mikasa_core::jobs::JobId, UnboundedReceiver<Job>) {
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    let (sender, events) = unbounded_channel();
    let sidecars = Sidecars::new(archive.parent().unwrap().to_path_buf());
    let runner = JobRunner::new(
        Arc::new(registry),
        Arc::new(Forward(sender)),
        Arc::new(sidecars),
        1,
    );
    let files = vec![inspect(archive)];
    let settings = Arc::new(Settings::default());
    let ids = runner.start(
        "archive.extract",
        files,
        OptionValues::default(),
        settings,
        None,
    );
    (runner, ids.unwrap()[0], events)
}

async fn next(events: &mut UnboundedReceiver<Job>, status: JobStatus) -> Job {
    loop {
        let job = events.recv().await.unwrap();
        let terminal = matches!(
            job.status,
            JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled
        );
        if job.status == status || terminal {
            return job;
        }
    }
}

#[tokio::test]
async fn protected_zip_asks_for_the_password_until_it_is_right() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("locked.zip");
    let options = SimpleFileOptions::default()
        .with_deprecated_encryption(b"secret")
        .unwrap();
    zip(&archive, &[("docs/readme.txt", README)], options);
    let (runner, id, mut events) = start(&archive);
    let asked = next(&mut events, JobStatus::WaitingForPassword).await;
    let required = mikasa_core::errors::OpError::PasswordRequired.message();
    assert_eq!(asked.password_prompt, Some(required));
    runner.answer_password(id, "wrong".into());
    let asked = next(&mut events, JobStatus::WaitingForPassword).await;
    let wrong = mikasa_core::errors::OpError::WrongPassword.message();
    assert_eq!(asked.password_prompt, Some(wrong));
    runner.answer_password(id, "secret".into());
    let extracted = output(&next(&mut events, JobStatus::Done).await);
    let expected = [("docs/readme.txt".to_string(), README.to_vec())];
    assert_eq!(files(&extracted), expected);
}

#[tokio::test]
async fn growth_past_twenty_times_the_archive_asks_to_continue() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("zeros.zip");
    let zeros = vec![0u8; 4 * 1024 * 1024];
    zip(
        &archive,
        &[("zeros.bin", &zeros)],
        SimpleFileOptions::default(),
    );
    assert!(fs::metadata(&archive).unwrap().len() * 20 < zeros.len() as u64);

    let (runner, id, mut events) = start(&archive);
    let asked = next(&mut events, JobStatus::WaitingForConfirmation).await;
    assert!(asked.confirm_prompt.unwrap().contains("20 times"));
    runner.cancel(id);
    assert_eq!(
        next(&mut events, JobStatus::Cancelled).await.status,
        JobStatus::Cancelled
    );
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        1,
        "only the archive remains"
    );

    let (runner, id, mut events) = start(&archive);
    next(&mut events, JobStatus::WaitingForConfirmation).await;
    runner.confirm(id);
    let extracted = output(&next(&mut events, JobStatus::Done).await);
    assert_eq!(fs::read(extracted.join("zeros.bin")).unwrap(), zeros);
}
