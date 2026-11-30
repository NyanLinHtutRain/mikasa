use mikasa_core::sidecar::Sidecars;
use mikasa_engines::libreoffice::{convert, find_soffice};
use std::fs;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

/// The installed LibreOffice, or `None` so the test can return early on machines without it.
fn libreoffice() -> Option<Sidecars> {
    let found = find_soffice(None);
    if found.is_none() {
        eprintln!("LibreOffice is not installed; skipping.");
    }
    found.map(|soffice| Sidecars::new(PathBuf::new()).with_soffice(Some(soffice)))
}

fn text_file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(format!("{name}.txt"));
    fs::write(&path, format!("Hello from {name}.\n")).unwrap();
    path
}

#[tokio::test]
#[ignore = "needs LibreOffice"]
async fn parallel_conversions_do_not_conflict() {
    let Some(sidecars) = libreoffice() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let inputs = ["first", "second", "third"].map(|name| text_file(dir.path(), name));
    let outputs = inputs.clone().map(|input| input.with_extension("pdf"));
    let cancel = CancellationToken::new();
    let (first, second, third) = tokio::join!(
        convert(&sidecars, &inputs[0], "pdf", &outputs[0], &cancel),
        convert(&sidecars, &inputs[1], "pdf", &outputs[1], &cancel),
        convert(&sidecars, &inputs[2], "pdf", &outputs[2], &cancel),
    );
    for result in [first, second, third] {
        result.unwrap();
    }
    for output in &outputs {
        assert!(fs::read(output).unwrap().starts_with(b"%PDF-"));
    }
}
