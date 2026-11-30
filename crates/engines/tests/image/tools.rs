use crate::support::{self, decode, jobs, noise, options};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, Rgba, RgbaImage};
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{JobOutput, OptionValue, OptionValues, Registry};
use mikasa_core::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

fn text(value: &str) -> OptionValue {
    OptionValue::Text(value.into())
}

/// Runs `operation` on `inputs` and returns each job's output, failing the test on a failed job.
async fn tool(operation: &str, inputs: &[&Path], options: OptionValues) -> Vec<JobOutput> {
    jobs(operation, inputs, options, Settings::default())
        .await
        .into_iter()
        .map(|job| {
            assert_eq!(job.status, JobStatus::Done, "{operation}: {:?}", job.error);
            job.output.unwrap()
        })
        .collect()
}

async fn one(operation: &str, input: &Path, options: OptionValues) -> (PathBuf, Option<String>) {
    let mut output = tool(operation, &[input], options).await.remove(0);
    (output.files.remove(0), output.text)
}

fn name(path: &Path) -> &str {
    path.file_name().unwrap().to_str().unwrap()
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).unwrap().len()
}

fn jpeg_size(pixels: &RgbaImage, quality: u8) -> u64 {
    let mut bytes = Vec::new();
    let rgb = DynamicImage::ImageRgba8(pixels.clone()).to_rgb8();
    DynamicImage::ImageRgb8(rgb)
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, quality))
        .unwrap();
    bytes.len() as u64
}

fn assert_near_target(output: &Path, target: u64) {
    let reached = size(output);
    assert!(reached <= target, "{reached} is above {target}");
    assert!(
        reached * 10 >= target * 9,
        "{reached} is not within 10% of {target}"
    );
}

#[test]
fn tools_accept_raster_images_only() {
    let dir = tempfile::tempdir().unwrap();
    let png = support::write(dir.path(), "a", Format::Png, &noise(4, 4));
    let svg = dir.path().join("b.svg");
    fs::write(
        &svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#,
    )
    .unwrap();
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    for id in ["image.resize", "image.rotate", "image.compress"] {
        let operation = registry.get(id).unwrap();
        assert!(operation.accepts(&[inspect(&png)]), "{id}");
        assert!(!operation.accepts(&[inspect(&png), inspect(&svg)]), "{id}");
    }
}

#[tokio::test]
async fn resize_fits_every_file_inside_the_box() {
    let dir = tempfile::tempdir().unwrap();
    let wide = noise(16, 8);
    let tall = noise(8, 16);
    let inputs = [
        support::write(dir.path(), "wide", Format::Jpg, &wide),
        support::write(dir.path(), "tall", Format::Png, &tall),
        support::write(dir.path(), "web", Format::Webp, &wide),
    ];
    let paths: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
    let box_8 = options(&[
        ("width", OptionValue::Number(8.0)),
        ("height", OptionValue::Number(8.0)),
    ]);
    let outputs = tool("image.resize", &paths, box_8).await;
    let expected = [
        ("wide-resized.jpg", Format::Jpg, (8, 4)),
        ("tall-resized.png", Format::Png, (4, 8)),
        ("web-resized.webp", Format::Webp, (8, 4)),
    ];
    for (output, (file, format, dimensions)) in outputs.iter().zip(expected) {
        let path = &output.files[0];
        assert_eq!(name(path), file);
        assert_eq!(inspect(path).format, Some(format));
        assert_eq!(decode(path, format).dimensions(), dimensions, "{file}");
    }
}

#[tokio::test]
async fn resize_stretches_without_aspect_ratio_and_scales_by_percentage() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "photo", Format::Png, &noise(16, 8));
    let stretch = options(&[
        ("width", OptionValue::Number(5.0)),
        ("height", OptionValue::Number(7.0)),
        ("keepAspectRatio", OptionValue::Bool(false)),
    ]);
    let (stretched, _) = one("image.resize", &input, stretch).await;
    assert_eq!(decode(&stretched, Format::Png).dimensions(), (5, 7));
    let half = options(&[
        ("resizeMode", text("percent")),
        ("percent", OptionValue::Number(50.0)),
    ]);
    let (halved, _) = one("image.resize", &input, half).await;
    assert_eq!(decode(&halved, Format::Png).dimensions(), (8, 4));
}

#[tokio::test]
async fn resize_beyond_the_largest_side_fails_with_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "strip", Format::Png, &noise(1700, 1));
    let tenfold = options(&[
        ("resizeMode", text("percent")),
        ("percent", OptionValue::Number(1000.0)),
    ]);
    let job = jobs("image.resize", &[&input], tenfold, Settings::default())
        .await
        .remove(0);
    assert_eq!(job.status, JobStatus::Failed);
    assert!(job.error.unwrap().message.contains("16384"));
}

#[tokio::test]
async fn rotate_and_flip_move_the_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let pixels = RgbaImage::from_fn(3, 2, |x, y| Rgba(if (x, y) == (0, 0) { RED } else { BLUE }));
    let input = support::write(dir.path(), "corner", Format::Png, &pixels);
    let cases = [
        ("right", "corner-rotated.png", (2, 3), (1, 0)),
        ("left", "corner-rotated (2).png", (2, 3), (0, 2)),
        ("half", "corner-rotated (3).png", (3, 2), (2, 1)),
        ("flipHorizontal", "corner-flipped.png", (3, 2), (2, 0)),
        ("flipVertical", "corner-flipped (2).png", (3, 2), (0, 1)),
    ];
    for (turn, file, dimensions, (x, y)) in cases {
        let (output, _) = one("image.rotate", &input, options(&[("turn", text(turn))])).await;
        assert_eq!(name(&output), file);
        let decoded = decode(&output, Format::Png);
        assert_eq!(decoded.dimensions(), dimensions, "{turn}");
        assert_eq!(decoded.get_pixel(x, y).0, RED, "{turn}");
    }
}

#[tokio::test]
async fn compress_presets_shrink_every_file() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = [
        support::write(dir.path(), "a", Format::Png, &noise(64, 64)),
        support::write(dir.path(), "b", Format::Png, &noise(48, 48)),
    ];
    let paths: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
    let to_jpg = options(&[("outputFormat", text("jpg"))]);
    let outputs = tool("image.compress", &paths, to_jpg).await;
    for (input, output) in inputs.iter().zip(&outputs) {
        let path = &output.files[0];
        assert_eq!(inspect(path).format, Some(Format::Jpg));
        assert!(size(path) < size(input), "{path:?}");
        assert_eq!(output.text, None);
    }
    assert_eq!(name(&outputs[0].files[0]), "a-compressed.jpg");
    let high = options(&[("preset", text("high"))]);
    let small = options(&[("preset", text("small"))]);
    let jpg = support::write(dir.path(), "photo", Format::Jpg, &noise(64, 64));
    let (high, _) = one("image.compress", &jpg, high).await;
    let (small, _) = one("image.compress", &jpg, small).await;
    assert!(size(&small) < size(&high));
}

#[tokio::test]
async fn small_preset_downscales_and_lossless_presets_say_when_nothing_was_saved() {
    let dir = tempfile::tempdir().unwrap();
    let wide = support::write(dir.path(), "wide", Format::Jpg, &noise(2400, 30));
    let (small, _) = one(
        "image.compress",
        &wide,
        options(&[("preset", text("small"))]),
    )
    .await;
    assert_eq!(decode(&small, Format::Jpg).dimensions(), (1920, 24));
    let png = support::write(dir.path(), "noise", Format::Png, &noise(32, 32));
    let (output, note) = one("image.compress", &png, OptionValues::default()).await;
    assert_eq!(inspect(&output).format, Some(Format::Png));
    assert!(note.unwrap().starts_with("noise.png did not get smaller"));
}

fn target(bytes: u64) -> OptionValues {
    options(&[
        ("compressMode", text("target")),
        ("targetSize", OptionValue::Bytes(bytes)),
        ("outputFormat", text("jpg")),
    ])
}

#[tokio::test]
async fn target_size_searches_quality_then_scale() {
    let dir = tempfile::tempdir().unwrap();
    let pixels = noise(128, 128);
    let input = support::write(dir.path(), "photo", Format::Png, &pixels);
    let by_quality = (jpeg_size(&pixels, 40) + jpeg_size(&pixels, 94)) / 2;
    let (output, note) = one("image.compress", &input, target(by_quality)).await;
    assert_near_target(&output, by_quality);
    assert_eq!(decode(&output, Format::Jpg).dimensions(), (128, 128));
    assert_eq!(note, None);
    let by_scale = jpeg_size(&pixels, 40) / 3;
    let (output, note) = one("image.compress", &input, target(by_scale)).await;
    assert_near_target(&output, by_scale);
    assert!(decode(&output, Format::Jpg).width() < 128);
    assert_eq!(note, None);
}

#[tokio::test]
async fn lossless_target_size_scales_the_image() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "noise", Format::Png, &noise(128, 128));
    let half = size(&input) / 2;
    let mut lossless = target(half);
    lossless.insert("outputFormat", text("original"));
    let (output, _) = one("image.compress", &input, lossless).await;
    assert_eq!(inspect(&output).format, Some(Format::Png));
    assert_near_target(&output, half);
}

#[tokio::test]
async fn unreachable_target_keeps_the_smallest_result_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "photo", Format::Png, &noise(128, 128));
    let (output, note) = one("image.compress", &input, target(100)).await;
    assert!(size(&output) > 100);
    let note = note.unwrap();
    assert!(
        note.starts_with("The smallest photo.png could get is "),
        "{note}"
    );
    assert!(note.contains("above the 1 KB target"), "{note}");
}
