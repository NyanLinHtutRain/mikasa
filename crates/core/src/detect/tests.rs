use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::{EMPTY, FileInfo, UNREADABLE, UNSUPPORTED, inspect};
use crate::catalog::{Family, Format};
use samples::{ole, padded, samples, zip};

mod samples;

fn write(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write sample");
    path
}

fn detect(name: &str, bytes: &[u8]) -> FileInfo {
    let dir = TempDir::new().expect("temp dir");
    inspect(&write(&dir, name, bytes))
}

#[test]
fn detects_every_format_from_content() {
    let samples = samples();
    for (name, bytes, expected) in &samples {
        let info = detect(name, bytes);
        assert_eq!(
            info.format,
            Some(*expected),
            "{expected:?}: {:?}",
            info.reason
        );
        assert_eq!(info.family, Some(expected.family()));
        assert_eq!(info.reason, None);
    }
    let output_only = [Format::PdfA, Format::Rtfd];
    for format in Format::ALL.iter().filter(|f| !output_only.contains(f)) {
        assert!(
            samples.iter().any(|s| s.2 == *format),
            "no sample for {format:?}"
        );
    }
}

#[test]
fn content_wins_over_a_wrong_extension() {
    let png = b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR";
    assert_eq!(detect("photo.jpg", png).format, Some(Format::Png));
    let text = b"export const answer = 42;\n";
    assert_eq!(detect("app.ts", text).format, Some(Format::Txt));
}

#[test]
fn detects_secondary_signatures() {
    let packet = padded(vec![0x47, 0x40, 0, 0x10], 188);
    assert_eq!(detect("clip", &packet.repeat(3)).format, Some(Format::Mpeg));
    assert_eq!(
        detect("sound", b"\xFF\xF1\x50\x80\x02\x1F\xFC").format,
        Some(Format::M4a)
    );
    let utf16 = [
        &[0xFF, 0xFE][..],
        &"WEBVTT\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    ]
    .concat();
    assert_eq!(detect("subs", &utf16).format, Some(Format::Vtt));
}

#[test]
fn text_starting_with_bm_is_not_bmp() {
    assert_eq!(
        detect("cars", b"BMW and Audi are car makers.\n").format,
        Some(Format::Txt)
    );
}

#[test]
fn mismatched_content_is_unsupported_with_reason() {
    let info = detect("x.png", &[0u8, 0xFE, 0x13, 0x37].repeat(64));
    assert_eq!(info.format, None);
    assert_eq!(
        info.reason.as_deref(),
        Some("The file content does not match its .png extension.")
    );
}

#[test]
fn unknown_files_are_unsupported() {
    let unknown = detect("x.bin", &[0u8, 0xFE, 0x13, 0x37].repeat(64));
    assert_eq!(unknown.reason.as_deref(), Some(UNSUPPORTED));
    let numbers = zip(&[
        ("Index/Document.iwa", b"\0"),
        ("Index/CalculationEngine.iwa", b"\0"),
    ]);
    let numbers = detect("budget.numbers", &numbers);
    assert_eq!(
        (numbers.format, numbers.reason.as_deref()),
        (None, Some(UNSUPPORTED))
    );
    let word = detect("letter.doc", &ole("/WordDocument"));
    assert_eq!(
        (word.format, word.reason.as_deref()),
        (None, Some(UNSUPPORTED))
    );
    assert_eq!(detect("blank.txt", b"").reason.as_deref(), Some(EMPTY));
}

#[test]
fn reports_name_size_and_unreadable_paths() {
    let info = detect("Report Final.pdf", b"%PDF-1.4\n");
    assert_eq!(
        (info.name.as_str(), info.size, info.is_dir),
        ("Report Final.pdf", 9, false)
    );
    let missing = inspect(Path::new("/nonexistent/mikasa/file.pdf"));
    assert_eq!(
        (missing.format, missing.reason.as_deref()),
        (None, Some(UNREADABLE))
    );
}

#[test]
fn folders_and_rtfd_bundles() {
    let dir = TempDir::new().expect("temp dir");
    let folder = inspect(dir.path());
    assert!(folder.is_dir);
    assert_eq!((folder.format, folder.reason), (None, None));

    let bundle = dir.path().join("Letter.rtfd");
    fs::create_dir(&bundle).expect("bundle");
    fs::write(bundle.join("TXT.rtf"), b"{\\rtf1 Hi}").expect("rtf");
    let rtfd = inspect(&bundle);
    assert!(rtfd.is_dir);
    assert_eq!(rtfd.format, Some(Format::Rtfd));
    assert_eq!(rtfd.family, Some(Family::Document));
}
