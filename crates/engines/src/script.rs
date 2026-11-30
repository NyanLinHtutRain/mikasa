use mikasa_core::errors::OpError;
use std::io::Write;
use tempfile::NamedTempFile;

/// Writes a sidecar script `source` to a temporary file ending in `suffix`, such as `.js`.
pub(crate) fn write(source: &str, suffix: &str) -> Result<NamedTempFile, OpError> {
    let mut file = tempfile::Builder::new().suffix(suffix).tempfile()?;
    file.write_all(source.as_bytes())?;
    Ok(file)
}
