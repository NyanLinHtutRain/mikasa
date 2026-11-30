use crate::support::{self, jobs};
use image::{Rgba, RgbaImage, imageops};
use imageproc::geometric_transformations::{Border, Interpolation, rotate_about_center_no_crop};
use mikasa_core::catalog::Format;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::OptionValues;
use mikasa_core::settings::Settings;
use rxing::{BarcodeFormat, MultiFormatWriter, Writer};
use std::path::Path;
const INK: Rgba<u8> = Rgba([0, 0, 0, 255]);
const PAPER: Rgba<u8> = Rgba([255, 255, 255, 255]);
const CLEAR: Rgba<u8> = Rgba([0, 0, 0, 0]);
/// `contents` drawn as `format`, `width` by `height` pixels with its quiet zone, on `paper`.
fn code(
    contents: &str,
    format: BarcodeFormat,
    width: u32,
    height: u32,
    paper: Rgba<u8>,
) -> RgbaImage {
    let matrix = MultiFormatWriter
        .encode(contents, &format, width as i32, height as i32)
        .unwrap();
    RgbaImage::from_fn(matrix.width(), matrix.height(), |x, y| {
        if matrix.get(x, y) { INK } else { paper }
    })
}
fn qr(contents: &str) -> RgbaImage {
    code(contents, BarcodeFormat::QR_CODE, 200, 200, PAPER)
}
/// Runs Read QR code on `input` and returns the job's text.
async fn read(input: &Path) -> String {
    let job = jobs(
        "image.qr",
        &[input],
        OptionValues::default(),
        Settings::default(),
    )
    .await
    .remove(0);
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let output = job.output.unwrap();
    assert!(output.files.is_empty(), "no output file");
    output.text.unwrap()
}
#[tokio::test]
async fn reads_a_qr_code() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(
        dir.path(),
        "code",
        Format::Png,
        &qr("https://example.com/ü"),
    );
    assert_eq!(read(&input).await, "https://example.com/ü");
}
#[tokio::test]
async fn reads_a_rotated_qr_code() {
    let dir = tempfile::tempdir().unwrap();
    let turned = rotate_about_center_no_crop(
        &qr("Turned"),
        0.5,
        Interpolation::Bilinear,
        Border::Constant(PAPER),
    );
    let input = support::write(dir.path(), "turned", Format::Jpg, &turned);
    assert_eq!(read(&input).await, "Turned");
}
#[tokio::test]
async fn lists_every_code_in_reading_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut sheet = RgbaImage::from_pixel(560, 400, PAPER);
    imageops::overlay(&mut sheet, &qr("Second"), 320, 40);
    imageops::overlay(&mut sheet, &qr("First"), 40, 20);
    let barcode = code("MIKASA-128", BarcodeFormat::CODE_128, 400, 100, PAPER);
    imageops::overlay(&mut sheet, &barcode, 80, 280);
    let input = support::write(dir.path(), "sheet", Format::Png, &sheet);
    assert_eq!(read(&input).await, "First\n\nSecond\n\nMIKASA-128");
}
#[tokio::test]
async fn reads_codes_on_a_transparent_background() {
    let dir = tempfile::tempdir().unwrap();
    let clear = code("Clear", BarcodeFormat::QR_CODE, 200, 200, CLEAR);
    let input = support::write(dir.path(), "clear", Format::Png, &clear);
    assert_eq!(read(&input).await, "Clear");
}
#[tokio::test]
async fn says_so_when_there_is_no_code() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "plain", Format::Webp, &support::noise(64, 64));
    assert!(
        read(&input)
            .await
            .starts_with("No QR code or barcode was found")
    );
}
