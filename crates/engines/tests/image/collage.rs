use crate::support::{self, decode, jobs, near, options};
use image::{Rgba, RgbaImage};
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{OptionValue, OptionValues, Registry};
use mikasa_core::settings::Settings;
use std::path::{Path, PathBuf};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GRAY: [u8; 4] = [128, 128, 128, 255];

fn solid(width: u32, height: u32, color: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba(color))
}

fn text(value: &str) -> OptionValue {
    OptionValue::Text(value.into())
}

fn layout(name: &str, spacing: f64, order: &[u32]) -> OptionValues {
    options(&[
        ("layout", text(name)),
        ("spacing", OptionValue::Number(spacing)),
        ("background", text("#808080")),
        ("order", OptionValue::Order(order.to_vec())),
    ])
}

/// Runs the collage on `inputs` and returns its one output file.
async fn collage(inputs: &[&Path], options: OptionValues) -> PathBuf {
    let mut finished = jobs("image.collage", inputs, options, Settings::default()).await;
    assert_eq!(finished.len(), 1, "a collage is one job");
    let job = finished.remove(0);
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let mut files = job.output.unwrap().files;
    assert_eq!(files.len(), 1);
    files.remove(0)
}

fn assert_pixels(image: &RgbaImage, expected: &[((u32, u32), [u8; 4])], tolerance: u8) {
    for &((x, y), color) in expected {
        let pixel = image.get_pixel(x, y).0;
        assert!(near(pixel, color, tolerance), "({x}, {y}): {pixel:?}");
    }
}

#[test]
fn collage_needs_several_raster_images() {
    let dir = tempfile::tempdir().unwrap();
    let a = support::write(dir.path(), "a", Format::Png, &solid(4, 4, RED));
    let b = support::write(dir.path(), "b", Format::Jpg, &solid(4, 4, BLUE));
    let mut registry = Registry::default();
    mikasa_engines::register_all(&mut registry);
    let operation = registry.get("image.collage").unwrap();
    assert!(operation.accepts(&[inspect(&a), inspect(&b)]));
    assert!(!operation.accepts(&[inspect(&a)]));
}

#[tokio::test]
async fn row_scales_to_the_smallest_height_in_the_chosen_order() {
    let dir = tempfile::tempdir().unwrap();
    let red = support::write(dir.path(), "a", Format::Png, &solid(40, 30, RED));
    let blue = support::write(dir.path(), "b", Format::Webp, &solid(20, 40, BLUE));
    let output = collage(&[&red, &blue], layout("row", 4.0, &[1, 0])).await;
    assert_eq!(output.file_name().unwrap(), "b-collage.png");
    let pixels = decode(&output, Format::Png);
    assert_eq!(pixels.dimensions(), (67, 38));
    let expected = [((11, 19), BLUE), ((43, 19), RED), ((1, 1), GRAY)];
    assert_pixels(&pixels, &expected, 0);
}

#[tokio::test]
async fn column_scales_to_the_smallest_width_and_saves_the_chosen_format() {
    let dir = tempfile::tempdir().unwrap();
    let red = support::write(dir.path(), "a", Format::Png, &solid(40, 30, RED));
    let blue = support::write(dir.path(), "b", Format::Png, &solid(20, 40, BLUE));
    let mut options = layout("column", 0.0, &[0, 1]);
    options.insert("outputFormat", text("jpg"));
    let output = collage(&[&red, &blue], options).await;
    assert_eq!(output.file_name().unwrap(), "a-collage.jpg");
    assert_eq!(inspect(&output).format, Some(Format::Jpg));
    let pixels = decode(&output, Format::Jpg);
    assert_eq!(pixels.dimensions(), (20, 55));
    assert_pixels(&pixels, &[((10, 7), RED), ((10, 35), BLUE)], 24);
}

#[tokio::test]
async fn grid_fits_each_image_in_equal_cells() {
    let dir = tempfile::tempdir().unwrap();
    let red = support::write(dir.path(), "a", Format::Png, &solid(40, 30, RED));
    let blue = support::write(dir.path(), "b", Format::Bmp, &solid(20, 40, BLUE));
    let green = support::write(dir.path(), "c", Format::Tiff, &solid(30, 30, GREEN));
    let output = collage(&[&red, &blue, &green], layout("grid", 2.0, &[0, 1, 2])).await;
    let pixels = decode(&output, Format::Png);
    assert_eq!(pixels.dimensions(), (46, 66));
    let expected = [
        ((12, 16), RED),
        ((12, 4), GRAY),
        ((33, 17), BLUE),
        ((12, 49), GREEN),
        ((35, 50), GRAY),
    ];
    assert_pixels(&pixels, &expected, 0);
}
