use mikasa_clean::{Input, Options, Style, clean};
use std::fs;
use std::path::{Path, PathBuf};
fn samples(suffix: &str) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
    let mut inputs: Vec<_> = fs::read_dir(&dir)
        .expect("samples folder")
        .map(|entry| entry.expect("sample entry").path())
        .filter(|path| path.to_string_lossy().ends_with(suffix))
        .collect();
    inputs.sort();
    assert!(
        !inputs.is_empty(),
        "no {suffix} samples in {}",
        dir.display()
    );
    inputs
}
fn compare(
    input: &Path,
    input_suffix: &str,
    expected_suffix: &str,
    actual: &str,
) -> Option<String> {
    let expected_path = input
        .to_string_lossy()
        .replace(input_suffix, expected_suffix);
    let expected = fs::read_to_string(&expected_path).expect("expected sample");
    (actual.trim() != expected.trim()).then(|| {
        format!(
            "{expected_path}\n--- expected\n{}\n--- actual\n{}",
            expected.trim(),
            actual.trim()
        )
    })
}
#[test]
fn samples_match_their_expected_html() {
    let mut failures = Vec::new();
    for input in samples(".input.html") {
        let source = fs::read_to_string(&input).expect("input sample");
        let output = clean(Input::Html(source), &Options::default());
        let actual = output.html.unwrap_or_default();
        failures.extend(compare(&input, ".input.html", ".expected.html", &actual));
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
#[test]
fn text_samples_match_their_expected_output_in_all_three_styles() {
    let mut failures = Vec::new();
    for input in samples(".input.md") {
        let source = fs::read_to_string(&input).expect("input sample");
        for (style, suffix) in [
            (Style::RichText, ".expected.html"),
            (Style::Markdown, ".expected.md"),
            (Style::PlainText, ".expected.txt"),
        ] {
            let options = Options {
                style,
                ..Options::default()
            };
            let output = clean(Input::Text(source.clone()), &options);
            let actual = match style {
                Style::RichText => output.html.unwrap_or_default(),
                Style::Markdown => output.markdown.unwrap_or_default(),
                Style::PlainText => output.text,
            };
            failures.extend(compare(&input, ".input.md", suffix, &actual));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
