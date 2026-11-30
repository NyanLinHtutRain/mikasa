use crate::support::{self, run};
use image::{Rgba, RgbaImage};
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
fn image(dir: &Path, name: &str, format: Format, width: u32, height: u32) -> PathBuf {
    let pixels = RgbaImage::from_pixel(width, height, Rgba([200, 30, 30, 255]));
    support::write(dir, name, format, &pixels)
}
fn options(entries: &[(&str, OptionValue)]) -> OptionValues {
    let mut options = OptionValues::default();
    for (key, value) in entries {
        options.insert(*key, value.clone());
    }
    options
}
async fn to_pdf(inputs: &[&Path], options: OptionValues) -> Vec<PathBuf> {
    run(inputs, Format::Pdf, options, Settings::default()).await
}
/// Width and height of every page, in page order.
fn pages(pdf: &Path) -> Vec<(f32, f32)> {
    let text = String::from_utf8_lossy(&fs::read(pdf).unwrap()).into_owned();
    text.match_indices("/MediaBox [")
        .map(|(at, key)| {
            let rest = &text[at + key.len()..];
            let numbers: Vec<f32> = rest[..rest.find(']').unwrap()]
                .split_whitespace()
                .map(|number| number.parse().unwrap())
                .collect();
            (numbers[2], numbers[3])
        })
        .collect()
}
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
#[tokio::test]
async fn single_image_becomes_a_one_page_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let clear = RgbaImage::from_fn(8, 6, |x, _| Rgba([0, 0, 255, if x < 4 { 0 } else { 255 }]));
    let input = support::write(dir.path(), "photo", Format::Png, &clear);
    let outputs = to_pdf(&[&input], OptionValues::default()).await;
    assert_eq!(outputs, [dir.path().join("photo.pdf")]);
    assert_eq!(inspect(&outputs[0]).format, Some(Format::Pdf));
    assert_eq!(pages(&outputs[0]), [(8.0, 6.0)]);
    let bytes = fs::read(&outputs[0]).unwrap();
    assert!(contains(&bytes, b"/FlateDecode"));
    assert!(contains(&bytes, b"/SMask"));
}
#[tokio::test]
async fn several_images_combine_into_one_pdf_in_selection_order() {
    let dir = tempfile::tempdir().unwrap();
    let first = image(dir.path(), "first", Format::Png, 10, 20);
    let second = image(dir.path(), "second", Format::Jpg, 30, 10);
    let third = image(dir.path(), "third", Format::Webp, 5, 5);
    let outputs = to_pdf(&[&first, &second, &third], OptionValues::default()).await;
    assert_eq!(outputs, [dir.path().join("first-combined.pdf")]);
    assert_eq!(pages(&outputs[0]), [(10.0, 20.0), (30.0, 10.0), (5.0, 5.0)]);
}
#[tokio::test]
async fn combine_off_writes_one_pdf_per_image() {
    let dir = tempfile::tempdir().unwrap();
    let first = image(dir.path(), "first", Format::Gif, 4, 4);
    let second = image(dir.path(), "second", Format::Tiff, 6, 3);
    let separate = options(&[("combine", OptionValue::Bool(false))]);
    let outputs = to_pdf(&[&first, &second], separate).await;
    assert_eq!(
        outputs,
        [dir.path().join("first.pdf"), dir.path().join("second.pdf")]
    );
    assert_eq!(pages(&outputs[1]), [(6.0, 3.0)]);
}
#[tokio::test]
async fn each_page_size_sets_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let wide = image(dir.path(), "wide", Format::Png, 1000, 500);
    for (choice, expected) in [
        ("fit", (1000.0, 500.0)),
        ("a4", (841.89, 595.276)),
        ("letter", (792.0, 612.0)),
    ] {
        let chosen = options(&[("pageSize", OptionValue::Text(choice.into()))]);
        let output = to_pdf(&[&wide], chosen).await.remove(0);
        assert_eq!(pages(&output), [expected], "{choice}");
        fs::remove_file(output).unwrap();
    }
}
#[tokio::test]
async fn jpeg_is_embedded_without_re_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let upright = image(dir.path(), "upright", Format::Jpg, 12, 7);
    let output = to_pdf(&[&upright], OptionValues::default()).await.remove(0);
    let bytes = fs::read(&output).unwrap();
    assert!(contains(&bytes, &fs::read(&upright).unwrap()));
    assert!(contains(&bytes, b"/DCTDecode"));
    assert_eq!(pages(&output), [(12.0, 7.0)]);
}
#[tokio::test]
async fn rotated_jpeg_keeps_its_data_and_turns_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let rotated = super::jpg_with_exif(dir.path(), 16, 8, 6);
    let output = to_pdf(&[&rotated], OptionValues::default()).await.remove(0);
    assert!(contains(
        &fs::read(&output).unwrap(),
        &fs::read(&rotated).unwrap()
    ));
    assert_eq!(pages(&output), [(8.0, 16.0)]);
}
