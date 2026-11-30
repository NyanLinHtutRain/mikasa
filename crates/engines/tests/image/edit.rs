use crate::support::{self, decode, jobs, near};
use image::{GenericImageView, Rgba, RgbaImage};
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{EditorKind, OptionValue, OptionValues, Registry};
use mikasa_core::settings::Settings;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// A square image with a different color in each quarter.
fn quarters(side: u32) -> RgbaImage {
    RgbaImage::from_fn(side, side, |x, y| {
        Rgba(match (x < side / 2, y < side / 2) {
            (true, true) => RED,
            (false, true) => GREEN,
            (true, false) => BLUE,
            (false, false) => WHITE,
        })
    })
}

fn spec(edit: Value) -> OptionValues {
    support::options(&[("edit", OptionValue::Edit(edit))])
}

async fn edit(operation: &str, input: &Path, edit: Value) -> PathBuf {
    let job = jobs(operation, &[input], spec(edit), Settings::default())
        .await
        .remove(0);
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    job.output.unwrap().files.remove(0)
}

fn gray(value: u8) -> RgbaImage {
    RgbaImage::from_pixel(4, 4, Rgba([value, value, value, 255]))
}

#[tokio::test]
async fn crop_keeps_only_the_chosen_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "photo", Format::Png, &quarters(8));
    let crop = json!({ "crop": { "x": 4, "y": 0, "width": 4, "height": 4 } });
    let output = edit("image.crop", &input, crop).await;
    assert_eq!(output.file_name().unwrap(), "photo-edited.png");
    let pixels = decode(&output, Format::Png);
    assert_eq!(pixels.dimensions(), (4, 4));
    assert!(pixels.pixels().all(|pixel| pixel.0 == GREEN));
}

#[tokio::test]
async fn adjustments_change_pixels_like_the_css_filters() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (
            gray(200),
            json!({ "brightness": 0.5 }),
            [100, 100, 100, 255],
        ),
        (gray(64), json!({ "exposure": 1.0 }), [128, 128, 128, 255]),
        (gray(64), json!({ "contrast": 2.0 }), [0, 0, 0, 255]),
        (
            RgbaImage::from_pixel(4, 4, Rgba(RED)),
            json!({ "saturation": 0.0 }),
            [54, 54, 54, 255],
        ),
    ];
    for (index, (pixels, adjust, expected)) in cases.into_iter().enumerate() {
        let name = format!("case-{index}");
        let input = support::write(dir.path(), &name, Format::Png, &pixels);
        let output = edit("image.adjust", &input, json!({ "adjust": adjust })).await;
        let pixel = decode(&output, Format::Png).get_pixel(1, 1).0;
        assert!(near(pixel, expected, 1), "{adjust}: {pixel:?}");
    }
}

#[tokio::test]
async fn crop_and_adjust_apply_in_one_save_and_keep_the_format() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "photo", Format::Jpg, &quarters(32));
    let both = json!({
        "crop": { "x": 0, "y": 16, "width": 16, "height": 16 },
        "adjust": { "brightness": 0.5 },
    });
    let output = edit("image.adjust", &input, both).await;
    assert_eq!(inspect(&output).format, Some(Format::Jpg));
    let pixels = decode(&output, Format::Jpg);
    assert_eq!(pixels.dimensions(), (16, 16));
    assert!(near(pixels.get_pixel(8, 8).0, [0, 0, 128, 255], 30));
}

#[tokio::test]
async fn a_crop_outside_the_image_fails_with_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "photo", Format::Png, &quarters(8));
    let crop = json!({ "crop": { "x": 6, "y": 0, "width": 4, "height": 4 } });
    let job = jobs("image.crop", &[&input], spec(crop), Settings::default())
        .await
        .remove(0);
    assert_eq!(job.status, JobStatus::Failed);
    assert_eq!(job.error.unwrap().code, "invalidOptions");
}

#[test]
fn crop_and_adjust_open_the_image_editor_for_one_image() {
    let dir = tempfile::tempdir().unwrap();
    let a = support::write(dir.path(), "a", Format::Png, &quarters(8));
    let b = support::write(dir.path(), "b", Format::Png, &quarters(8));
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    for id in ["image.crop", "image.adjust"] {
        let operation = registry.get(id).unwrap();
        assert_eq!(operation.descriptor().editor, Some(EditorKind::Image));
        assert!(operation.accepts(&[inspect(&a)]), "{id}");
        assert!(!operation.accepts(&[inspect(&a), inspect(&b)]), "{id}");
    }
}

#[test]
fn previews_are_downscaled_and_report_the_full_size() {
    let dir = tempfile::tempdir().unwrap();
    let wide = RgbaImage::from_pixel(3000, 1000, Rgba(RED));
    let input = support::write(dir.path(), "wide", Format::Jpg, &wide);
    let preview = mikasa_engines::image_preview(&input, Format::Jpg).unwrap();
    assert_eq!((preview.width, preview.height), (3000, 1000));
    assert_eq!(preview.format, Format::Jpg);
    let small = image::load_from_memory(&preview.bytes).unwrap();
    assert_eq!(small.dimensions().0, 2048);
    let pixels = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 0]));
    let clear = support::write(dir.path(), "clear", Format::Png, &pixels);
    let preview = mikasa_engines::image_preview(&clear, Format::Png).unwrap();
    assert_eq!(preview.format, Format::Png);
}
