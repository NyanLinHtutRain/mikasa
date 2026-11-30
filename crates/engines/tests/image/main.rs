mod heif;
mod pdf;
mod raw;
mod support;
mod svg;
use image::{Rgba, RgbaImage};
use little_exif::exif_tag::ExifTag;
use little_exif::filetype::FileExtension;
use little_exif::metadata::Metadata;
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use std::fs;
use std::path::Path;
use support::{RASTER, convert, decode, near};
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];
/// Left half `left`, right half `right`.
fn halves(left: [u8; 4], right: [u8; 4]) -> RgbaImage {
    RgbaImage::from_fn(8, 8, |x, _| Rgba(if x < 4 { left } else { right }))
}
fn options(entries: &[(&str, OptionValue)]) -> OptionValues {
    let mut options = OptionValues::default();
    for (key, value) in entries {
        options.insert(*key, value.clone());
    }
    options
}
#[tokio::test]
async fn every_input_converts_to_every_output() {
    let dir = tempfile::tempdir().unwrap();
    let pixels = halves(RED, BLUE);
    for from in RASTER {
        let input = support::write(dir.path(), &format!("from-{}", from.id()), from, &pixels);
        for to in RASTER.into_iter().filter(|to| *to != from) {
            let output = convert(&input, to, OptionValues::default(), Settings::default()).await;
            assert_eq!(inspect(&output).format, Some(to), "{from:?} to {to:?}");
            let decoded = decode(&output, to);
            assert_eq!(decoded.dimensions(), (8, 8), "{from:?} to {to:?}");
            assert!(
                near(decoded.get_pixel(1, 1).0, RED, 60),
                "{from:?} to {to:?}"
            );
            assert!(
                near(decoded.get_pixel(6, 6).0, BLUE, 60),
                "{from:?} to {to:?}"
            );
        }
    }
}
#[tokio::test]
async fn animated_input_uses_the_first_frame() {
    let dir = tempfile::tempdir().unwrap();
    let frames = [halves(RED, RED), halves(BLUE, BLUE)];
    for input in [
        support::animated_gif(dir.path(), &frames),
        support::animated_webp(dir.path(), &frames),
    ] {
        let output = convert(
            &input,
            Format::Png,
            OptionValues::default(),
            Settings::default(),
        )
        .await;
        let pixel = decode(&output, Format::Png).get_pixel(5, 5).0;
        assert!(near(pixel, RED, 10), "{input:?}");
    }
}
#[tokio::test]
async fn transparent_pixels_get_the_background_color() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "clear", Format::Png, &halves(CLEAR, RED));
    let green = options(&[("background", OptionValue::Text("#00ff00".into()))]);
    let jpg = convert(&input, Format::Jpg, green, Settings::default()).await;
    assert!(near(
        decode(&jpg, Format::Jpg).get_pixel(1, 1).0,
        [0, 255, 0, 255],
        10
    ));
    let default = convert(
        &input,
        Format::Bmp,
        OptionValues::default(),
        Settings::default(),
    )
    .await;
    assert_eq!(
        decode(&default, Format::Bmp).get_pixel(1, 1).0,
        [255, 255, 255, 255]
    );
}
#[tokio::test]
async fn transparency_is_kept_unless_turned_off() {
    let dir = tempfile::tempdir().unwrap();
    let input = support::write(dir.path(), "clear", Format::Png, &halves(CLEAR, RED));
    let kept = convert(
        &input,
        Format::Webp,
        OptionValues::default(),
        Settings::default(),
    )
    .await;
    assert_eq!(decode(&kept, Format::Webp).get_pixel(1, 1).0[3], 0);
    let off = options(&[("keepTransparency", OptionValue::Bool(false))]);
    let flat = convert(&input, Format::Tiff, off, Settings::default()).await;
    assert_eq!(
        decode(&flat, Format::Tiff).get_pixel(1, 1).0,
        [255, 255, 255, 255]
    );
}
fn jpg_with_exif(dir: &Path, width: u32, height: u32, orientation: u16) -> std::path::PathBuf {
    let pixels = RgbaImage::from_fn(width, height, |x, _| Rgba(if x == 0 { RED } else { BLUE }));
    let mut bytes = support::encode(Format::Jpg, &pixels);
    let mut metadata = Metadata::new();
    metadata.set_tag(ExifTag::ImageDescription("Mikasa test".into()));
    metadata.set_tag(ExifTag::Orientation(vec![orientation]));
    metadata
        .write_to_vec(&mut bytes, FileExtension::JPEG)
        .unwrap();
    let path = dir.join("photo.jpg");
    fs::write(&path, bytes).unwrap();
    path
}
fn exif(path: &Path, container: FileExtension) -> Option<Metadata> {
    let metadata = Metadata::new_from_vec(&fs::read(path).unwrap(), container).ok()?;
    let has_tags = metadata
        .get_ifds()
        .iter()
        .any(|ifd| !ifd.get_tags().is_empty());
    has_tags.then_some(metadata)
}
fn description(metadata: &Metadata) -> Option<String> {
    match metadata
        .get_tag(&ExifTag::ImageDescription(String::new()))
        .next()?
    {
        ExifTag::ImageDescription(text) => Some(text.trim_end_matches('\0').to_string()),
        _ => None,
    }
}
#[tokio::test]
async fn metadata_is_kept_or_dropped_per_setting() {
    let png = FileExtension::PNG {
        as_zTXt_chunk: false,
    };
    for (to, container) in [(Format::Png, png), (Format::Webp, FileExtension::WEBP)] {
        let dir = tempfile::tempdir().unwrap();
        let input = jpg_with_exif(dir.path(), 16, 16, 1);
        let kept = convert(&input, to, OptionValues::default(), Settings::default()).await;
        let metadata = exif(&kept, container).unwrap_or_else(|| panic!("{to:?} kept nothing"));
        assert_eq!(
            description(&metadata).as_deref(),
            Some("Mikasa test"),
            "{to:?}"
        );
        assert_eq!(decode(&kept, to).dimensions(), (16, 16), "{to:?}");
        let back = convert(
            &kept,
            Format::Jpg,
            OptionValues::default(),
            Settings::default(),
        )
        .await;
        let metadata = exif(&back, FileExtension::JPEG).unwrap_or_else(|| panic!("{to:?} to JPG"));
        assert_eq!(description(&metadata).as_deref(), Some("Mikasa test"));
        let off = Settings {
            keep_metadata: false,
            ..Settings::default()
        };
        let dropped = convert(&input, to, OptionValues::default(), off).await;
        assert!(exif(&dropped, container).is_none(), "{to:?}");
    }
}
#[tokio::test]
async fn exif_orientation_is_applied_and_reset() {
    let dir = tempfile::tempdir().unwrap();
    let input = jpg_with_exif(dir.path(), 16, 8, 6);
    let output = convert(
        &input,
        Format::Png,
        OptionValues::default(),
        Settings::default(),
    )
    .await;
    assert_eq!(decode(&output, Format::Png).dimensions(), (8, 16));
    let png = FileExtension::PNG {
        as_zTXt_chunk: false,
    };
    let metadata = exif(&output, png).unwrap();
    let orientation = metadata.get_tag(&ExifTag::Orientation(Vec::new())).next();
    assert!(matches!(orientation, Some(ExifTag::Orientation(values)) if values == &[1]));
}
#[tokio::test]
async fn quality_follows_the_setting_unless_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let noise = RgbaImage::from_fn(64, 64, |x, y| {
        let value = ((x * 37 + y * 91) % 256) as u8;
        Rgba([value, value.wrapping_mul(3), value.wrapping_mul(7), 255])
    });
    let input = support::write(dir.path(), "noise", Format::Png, &noise);
    let low = Settings {
        image_quality: 10,
        ..Settings::default()
    };
    let small = convert(&input, Format::Jpg, OptionValues::default(), low.clone()).await;
    let chosen = options(&[("imageQuality", OptionValue::Number(95.0))]);
    let large = convert(&input, Format::Jpg, chosen, low).await;
    let size = |path: &Path| fs::metadata(path).unwrap().len();
    assert!(
        size(&small) * 2 < size(&large),
        "{} vs {}",
        size(&small),
        size(&large)
    );
}
