//! Office conversions with the LibreOffice the user installed, run headless.
mod conversions;
mod detect;
mod layout;
mod pdf;

use mikasa_core::catalog::ConversionTable;
use mikasa_core::errors::OpError;
use mikasa_core::operations::EngineId;
use mikasa_core::sidecar::Sidecars;
use std::ffi::OsString;
use std::fmt::Write;
use std::path::Path;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub use detect::find_soffice;
pub(crate) use layout::{escape, number};

const TIMEOUT: Duration = Duration::from_secs(10 * 60);
pub(crate) fn add_conversions(table: &mut ConversionTable) {
    conversions::add_conversions(table);
    pdf::add_conversions(table);
}

/// Converts `input` with a LibreOffice `--convert-to` value such as `pdf` or `docx:MS Word 2007 XML`.
pub async fn convert(
    sidecars: &Sidecars,
    input: &Path,
    convert_to: &str,
    output: &Path,
    cancel: &CancellationToken,
) -> Result<(), OpError> {
    convert_filtered(sidecars, input, None, convert_to, output, cancel).await
}
/// Like [`convert`], opening `input` with the LibreOffice import filter `infilter` when given.
async fn convert_filtered(
    sidecars: &Sidecars,
    input: &Path,
    infilter: Option<&str>,
    convert_to: &str,
    output: &Path,
    cancel: &CancellationToken,
) -> Result<(), OpError> {
    let work = tempfile::tempdir()?;
    let out_dir = work.path().join("out");
    // A profile per job lets jobs run in parallel and ignores any LibreOffice window the user has open.
    let profile = format!(
        "-env:UserInstallation={}",
        file_url(&work.path().join("profile"))
    );
    let mut args: Vec<OsString> = vec![
        profile.into(),
        "--headless".into(),
        "--norestore".into(),
        "--nolockcheck".into(),
        "--convert-to".into(),
        convert_to.into(),
        "--outdir".into(),
        out_dir.clone().into(),
    ];
    if let Some(infilter) = infilter {
        args.push(format!("--infilter={infilter}").into());
    }
    args.push(input.into());
    run(sidecars, &args, cancel, TIMEOUT).await?;
    let extension = convert_to.split(':').next().unwrap_or(convert_to);
    let mut name = input.file_stem().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(extension);
    let written = out_dir.join(name);
    let wrote = tokio::fs::metadata(&written)
        .await
        .is_ok_and(|meta| meta.len() > 0);
    if !wrote {
        return Err(failed(
            "LibreOffice finished without writing a file. The document may be damaged or in a format it cannot read.",
        ));
    }
    tokio::fs::copy(&written, output).await?;
    Ok(())
}

async fn run(
    sidecars: &Sidecars,
    args: &[OsString],
    cancel: &CancellationToken,
    limit: Duration,
) -> Result<(), OpError> {
    match tokio::time::timeout(limit, sidecars.run_soffice(args, cancel)).await {
        Ok(result) => result,
        Err(_) => Err(failed(&format!(
            "LibreOffice did not finish within {} seconds.",
            limit.as_secs()
        ))),
    }
}

fn failed(details: &str) -> OpError {
    OpError::EngineFailed {
        engine: EngineId::LibreOffice.label().into(),
        details: details.into(),
    }
}

/// LibreOffice takes the profile folder as a `file://` URL on every OS.
fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from(if path.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            url.push(char::from(byte));
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn profile_urls_are_escaped_file_urls() {
        assert_eq!(
            file_url(Path::new("/tmp/My Jobs/ü/profile")),
            "file:///tmp/My%20Jobs/%C3%BC/profile"
        );
        assert_eq!(
            file_url(Path::new(r"C:\Users\me\Temp\profile")),
            "file:///C:/Users/me/Temp/profile"
        );
    }

    #[tokio::test]
    async fn converting_without_libreoffice_reports_it_missing() {
        let dir = tempfile::tempdir().unwrap();
        let sidecars = Sidecars::new(PathBuf::new());
        let result = convert(
            &sidecars,
            &dir.path().join("a.docx"),
            "pdf",
            &dir.path().join("a.pdf"),
            &CancellationToken::new(),
        )
        .await;
        assert!(matches!(
            result,
            Err(OpError::EngineMissing(EngineId::LibreOffice))
        ));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_run_that_writes_nothing_fails() {
        let dir = tempfile::tempdir().unwrap();
        let sidecars = Sidecars::new(PathBuf::new()).with_soffice(Some("/usr/bin/true".into()));
        let output = dir.path().join("a.pdf");
        let result = convert(
            &sidecars,
            &dir.path().join("a.docx"),
            "pdf",
            &output,
            &CancellationToken::new(),
        )
        .await;
        assert!(matches!(result, Err(OpError::EngineFailed { .. })));
        assert!(!output.exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_run_past_the_time_limit_fails() {
        let sidecars = Sidecars::new(PathBuf::new()).with_soffice(Some("/bin/sleep".into()));
        let args = [OsString::from("30")];
        let limit = Duration::from_millis(100);
        let started = std::time::Instant::now();
        let result = run(&sidecars, &args, &CancellationToken::new(), limit).await;
        let Err(OpError::EngineFailed { details, .. }) = result else {
            panic!("expected EngineFailed, got {result:?}");
        };
        assert!(details.contains("did not finish"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
