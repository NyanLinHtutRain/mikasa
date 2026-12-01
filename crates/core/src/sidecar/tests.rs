use std::time::{Duration, Instant};

use super::*;

fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

#[test]
fn file_names_follow_the_platform() {
    let name = Tool::Ffmpeg.file_name();
    if cfg!(windows) {
        assert_eq!(name, "ffmpeg.exe");
    } else {
        assert_eq!(name, "ffmpeg");
    }
}

#[test]
fn empty_and_absent_files_are_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let sidecars = Sidecars::new(dir.path().to_path_buf());
    fs::write(sidecars.path(Tool::Ffmpeg), b"").unwrap();
    fs::write(sidecars.path(Tool::Pandoc), b"binary").unwrap();
    assert!(!sidecars.is_available(Tool::Ffmpeg));
    assert!(!sidecars.is_available(Tool::Mutool));
    assert!(sidecars.is_available(Tool::Pandoc));
}

#[test]
fn ffmpeg_needs_ffprobe_too() {
    let dir = tempfile::tempdir().unwrap();
    let sidecars = Sidecars::new(dir.path().to_path_buf());
    fs::write(sidecars.path(Tool::Ffmpeg), b"binary").unwrap();
    assert!(!sidecars.availability().is_available(EngineId::Ffmpeg));
    fs::write(sidecars.path(Tool::Ffprobe), b"binary").unwrap();
    let engines = sidecars.availability();
    assert!(engines.is_available(EngineId::Ffmpeg));
    assert!(!engines.is_available(EngineId::Mupdf));
}

#[test]
fn libreoffice_is_available_once_soffice_is_found() {
    let sidecars = Sidecars::new(PathBuf::new());
    assert!(!sidecars.availability().is_available(EngineId::LibreOffice));
    let sidecars = sidecars.with_soffice(Some(PathBuf::from("/opt/soffice")));
    assert!(sidecars.availability().is_available(EngineId::LibreOffice));
}

#[tokio::test]
async fn running_soffice_without_libreoffice_reports_it_missing() {
    let result = Sidecars::new(PathBuf::new())
        .run_soffice(&[], &CancellationToken::new())
        .await;
    assert!(matches!(
        result,
        Err(OpError::EngineMissing(EngineId::LibreOffice))
    ));
}

#[tokio::test]
async fn stub_tool_reports_missing_engine() {
    let dir = tempfile::tempdir().unwrap();
    let sidecars = Sidecars::new(dir.path().to_path_buf());
    fs::write(sidecars.path(Tool::Gs), b"").unwrap();
    let result = sidecars
        .run(Tool::Gs, &[], &CancellationToken::new(), None)
        .await;
    assert!(matches!(
        result,
        Err(OpError::EngineMissing(EngineId::Ghostscript))
    ));
}

#[cfg(unix)]
mod unix {
    use super::*;

    /// Runs through `/bin/sh` so the test never executes a file it just wrote (ETXTBSY on Linux).
    async fn sh(
        script: &str,
        cancel: &CancellationToken,
        on_line: Option<&mut (dyn FnMut(&str) + Send)>,
    ) -> Result<String, OpError> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tool.sh");
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        let path = path.to_string_lossy().into_owned();
        run_program(
            "tool",
            Path::new("/bin/sh"),
            &args(&[&path]),
            cancel,
            on_line,
        )
        .await
    }

    #[tokio::test]
    async fn streams_stdout_lines_in_order() {
        let mut lines = Vec::new();
        let mut collect = |line: &str| lines.push(line.to_string());
        sh(
            "echo one; echo two >&2; printf 'two\\r\\n'; printf three",
            &CancellationToken::new(),
            Some(&mut collect),
        )
        .await
        .unwrap();
        assert_eq!(lines, ["one", "two", "three"]);
    }

    #[tokio::test]
    async fn cancellation_kills_the_child() {
        let cancel = CancellationToken::new();
        let trigger = cancel.clone();
        let mut pid = String::new();
        let mut on_line = |line: &str| {
            pid = line.to_string();
            trigger.cancel();
        };
        let started = Instant::now();
        let result = sh("echo $$; exec sleep 30", &cancel, Some(&mut on_line)).await;
        assert!(matches!(result, Err(OpError::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(5));
        let alive = std::process::Command::new("kill")
            .args(["-0", &pid])
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(!alive.success(), "process {pid} is still running");
    }

    #[tokio::test]
    async fn success_returns_the_end_of_stderr() {
        let log = sh(
            "echo out; echo measured >&2",
            &CancellationToken::new(),
            None,
        )
        .await;
        assert_eq!(log.unwrap(), "measured\n");
    }

    #[tokio::test]
    async fn failure_keeps_the_last_4_kb_of_stderr() {
        let expected: String = (1..=3000).map(|n| format!("{n}\n")).collect();
        let result = sh("seq 1 3000 >&2; exit 3", &CancellationToken::new(), None).await;
        let Err(OpError::EngineFailed { engine, details }) = result else {
            panic!("expected EngineFailed, got {result:?}");
        };
        assert_eq!(engine, "tool");
        assert_eq!(details, expected[expected.len() - STDERR_TAIL..]);
    }
}
#[tokio::test]
async fn pages_is_available_only_once_found() {
    let sidecars = Sidecars::new(PathBuf::new());
    assert!(!sidecars.availability().is_available(EngineId::Pages));
    let result = sidecars.run_pages(&[], &CancellationToken::new()).await;
    assert!(matches!(
        result,
        Err(OpError::EngineMissing(EngineId::Pages))
    ));
    let sidecars = sidecars.with_pages(true);
    assert!(sidecars.availability().is_available(EngineId::Pages));
}
