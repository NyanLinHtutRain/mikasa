use mikasa_core::sidecar::{Sidecars, Tool};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
/// Copies the host's downloaded sidecars into a folder laid out like the app's binary folder.
pub fn sidecars(tools: &[Tool]) -> (TempDir, Sidecars) {
    let dir = tempfile::tempdir().unwrap();
    let sidecars = Sidecars::new(dir.path().to_path_buf());
    for &tool in tools {
        fs::copy(downloaded(tool), sidecars.path(tool)).unwrap();
    }
    (dir, sidecars)
}
fn downloaded(tool: Tool) -> PathBuf {
    let target = match (std::env::consts::ARCH, std::env::consts::OS) {
        (arch, "macos") => format!("{arch}-apple-darwin"),
        (arch, "linux") => format!("{arch}-unknown-linux-gnu"),
        (arch, _) => format!("{arch}-pc-windows-msvc"),
    };
    let name = format!("{}-{target}{}", tool.name(), std::env::consts::EXE_SUFFIX);
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src-tauri/binaries")
        .join(name)
}
