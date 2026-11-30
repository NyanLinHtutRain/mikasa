use std::fs;
use std::path::Path;

use mikasa_clean::{Input, Options, clean};

#[test]
fn samples_match_their_expected_html() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
    let mut inputs: Vec<_> = fs::read_dir(&dir)
        .expect("samples folder")
        .map(|entry| entry.expect("sample entry").path())
        .filter(|path| path.to_string_lossy().ends_with(".input.html"))
        .collect();
    inputs.sort();
    assert!(!inputs.is_empty(), "no samples in {}", dir.display());
    let mut failures = Vec::new();
    for input in inputs {
        let expected_path = input
            .to_string_lossy()
            .replace(".input.html", ".expected.html");
        let source = fs::read_to_string(&input).expect("input sample");
        let expected = fs::read_to_string(&expected_path).expect("expected sample");
        let output = clean(Input::Html(source), &Options::default());
        let actual = output.html.unwrap_or_default();
        if actual.trim() != expected.trim() {
            failures.push(format!(
                "{}\n--- expected\n{}\n--- actual\n{}",
                input.display(),
                expected.trim(),
                actual.trim()
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
