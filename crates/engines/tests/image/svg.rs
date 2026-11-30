use crate::support::{RASTER, convert, decode, near};
use image::RgbaImage;
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
fn write_svg(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(format!("{name}.svg"));
    fs::write(&path, body).unwrap();
    path
}
async fn to_png(input: &Path, options: OptionValues) -> RgbaImage {
    let output = convert(input, Format::Png, options, Settings::default()).await;
    decode(&output, Format::Png)
}
fn width(pixels: u32) -> OptionValues {
    let mut options = OptionValues::default();
    options.insert("customWidth", OptionValue::Bool(true));
    options.insert("width", OptionValue::Number(f64::from(pixels)));
    options
}
#[tokio::test]
async fn svg_converts_to_every_raster_format() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_svg(
        dir.path(),
        "square",
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="red"/></svg>"#,
    );
    assert_eq!(inspect(&input).format, Some(Format::Svg));
    let heif = [Format::Heic, Format::Avif];
    for to in RASTER.into_iter().chain(heif) {
        let output = convert(&input, to, OptionValues::default(), Settings::default()).await;
        assert_eq!(inspect(&output).format, Some(to), "SVG to {to:?}");
        if !heif.contains(&to) {
            let pixels = decode(&output, to);
            assert_eq!(pixels.dimensions(), (16, 16), "SVG to {to:?}");
            assert!(near(pixels.get_pixel(8, 8).0, RED, 60), "SVG to {to:?}");
        }
    }
}
#[tokio::test]
async fn svg_text_is_drawn_with_system_fonts() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_svg(
        dir.path(),
        "text",
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="80"><rect width="240" height="80" fill="white"/><text x="10" y="60" font-family="sans-serif" font-size="48" fill="black">Mikasa</text></svg>"#,
    );
    let pixels = to_png(&input, OptionValues::default()).await;
    assert_eq!(pixels.dimensions(), (240, 80));
    let dark = pixels.pixels().filter(|pixel| pixel.0[0] < 100).count();
    assert!(dark > 200, "only {dark} text pixels");
}
#[tokio::test]
async fn svg_gradients_are_rendered() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_svg(
        dir.path(),
        "gradient",
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="10"><defs><linearGradient id="g"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient></defs><rect width="100" height="10" fill="url(#g)"/></svg>"#,
    );
    let pixels = to_png(&input, OptionValues::default()).await;
    assert!(near(pixels.get_pixel(0, 5).0, RED, 10));
    assert!(near(pixels.get_pixel(99, 5).0, BLUE, 10));
    let [red, green, blue, _] = pixels.get_pixel(50, 5).0;
    assert!(red.abs_diff(128) < 20 && blue.abs_diff(128) < 20 && green < 10);
}
#[tokio::test]
async fn unsized_svg_renders_2048_px_on_its_longest_side() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_svg(
        dir.path(),
        "unsized",
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50"><rect width="50" height="50" fill="red"/></svg>"#,
    );
    let pixels = to_png(&input, OptionValues::default()).await;
    assert_eq!(pixels.dimensions(), (2048, 1024));
    assert!(near(pixels.get_pixel(500, 500).0, RED, 10));
    assert_eq!(pixels.get_pixel(1500, 500).0[3], 0);
    let chosen = to_png(&input, width(300)).await;
    assert_eq!(chosen.dimensions(), (300, 150));
}
#[tokio::test]
async fn sized_svg_keeps_its_size_unless_a_width_is_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_svg(
        dir.path(),
        "sized",
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" viewBox="0 0 4 2"><rect width="4" height="2" fill="blue"/></svg>"#,
    );
    assert_eq!(
        to_png(&input, OptionValues::default()).await.dimensions(),
        (40, 20)
    );
    let chosen = to_png(&input, width(400)).await;
    assert_eq!(chosen.dimensions(), (400, 200));
    assert!(near(chosen.get_pixel(399, 199).0, BLUE, 10));
}
