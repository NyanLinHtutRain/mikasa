use mikasa_core::errors::OpError;
use mikasa_core::sidecar::{Sidecars, Tool};
use std::ffi::OsString;
use std::fs;
use tokio_util::sync::CancellationToken;
/// Converts RTF text to HTML, for clipboard content that has no HTML version.
pub async fn rtf_to_html(
    sidecars: &Sidecars,
    rtf: &str,
    cancel: &CancellationToken,
) -> Result<String, OpError> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("clipboard.rtf");
    let output = dir.path().join("clipboard.html");
    fs::write(&input, rtf)?;
    let args: Vec<OsString> = vec![
        "--from=rtf".into(),
        "--to=html".into(),
        "--output".into(),
        output.clone().into(),
        input.into(),
    ];
    sidecars.run(Tool::Pandoc, &args, cancel, None).await?;
    Ok(fs::read_to_string(output)?)
}
