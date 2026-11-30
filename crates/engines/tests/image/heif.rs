use crate::support::{self, RASTER, convert, decode, near};
use image::{Rgba, RgbaImage};
use libheif_rs::{
    Channel, ColorSpace, CompressionFormat, EncoderQuality, EncodingOptions, HeifContext, Image,
    ImageOrientation, LibHeif, RgbChroma,
};
use little_exif::exif_tag::ExifTag;
use little_exif::filetype::FileExtension;
use little_exif::metadata::Metadata;
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::operations::OptionValues;
use mikasa_core::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const HEIF: [Format; 2] = [Format::Heic, Format::Avif];

/// Top half red, bottom half blue, so lossy chroma blur stays away from the sampled pixels.
fn bands(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |_, y| {
        Rgba(if y < height / 2 { RED } else { BLUE })
    })
}

async fn to_png(input: &Path) -> RgbaImage {
    let output = convert(
        input,
        Format::Png,
        OptionValues::default(),
        Settings::default(),
    )
    .await;
    decode(&output, Format::Png)
}

fn assert_bands(pixels: &RgbaImage, context: &str) {
    let (width, height) = pixels.dimensions();
    assert!(near(pixels.get_pixel(width / 2, 2).0, RED, 60), "{context}");
    assert!(
        near(pixels.get_pixel(width / 2, height - 3).0, BLUE, 60),
        "{context}"
    );
}

#[tokio::test]
async fn heic_and_avif_round_trip_with_every_format() {
    let dir = tempfile::tempdir().unwrap();
    let png = support::write(dir.path(), "bands", Format::Png, &bands(16, 16));
    for heif in HEIF {
        let encoded = convert(&png, heif, OptionValues::default(), Settings::default()).await;
        assert_eq!(inspect(&encoded).format, Some(heif));
        let others = RASTER.into_iter().chain(HEIF).filter(|to| *to != heif);
        for to in others {
            let output = convert(&encoded, to, OptionValues::default(), Settings::default()).await;
            assert_eq!(inspect(&output).format, Some(to), "{heif:?} to {to:?}");
            let pixels = if HEIF.contains(&to) {
                to_png(&output).await
            } else {
                decode(&output, to)
            };
            assert_eq!(pixels.dimensions(), (16, 16), "{heif:?} to {to:?}");
            assert_bands(&pixels, &format!("{heif:?} to {to:?}"));
        }
    }
}

#[tokio::test]
async fn transparency_survives_heic_and_avif() {
    let dir = tempfile::tempdir().unwrap();
    let pixels = RgbaImage::from_fn(16, 16, |_, y| Rgba(if y < 8 { [0; 4] } else { RED }));
    let png = support::write(dir.path(), "clear", Format::Png, &pixels);
    for heif in HEIF {
        let encoded = convert(&png, heif, OptionValues::default(), Settings::default()).await;
        let back = to_png(&encoded).await;
        assert!(back.get_pixel(8, 2).0[3] < 20, "{heif:?}");
        assert!(near(back.get_pixel(8, 13).0, RED, 60), "{heif:?}");
    }
}

fn exif_block(orientation: u16) -> Vec<u8> {
    let mut metadata = Metadata::new();
    metadata.set_tag(ExifTag::ImageDescription("Mikasa test".into()));
    metadata.set_tag(ExifTag::Orientation(vec![orientation]));
    metadata.encode().unwrap()
}

/// A HEIC stored sideways like a phone photo: rotated pixels, a rotation property and EXIF orientation 6.
fn sideways_heic(dir: &Path) -> PathBuf {
    let upright = bands(8, 16);
    let stored = image::imageops::rotate270(&upright);
    let (width, height) = stored.dimensions();
    let mut image = Image::new(width, height, ColorSpace::Rgb(RgbChroma::Rgba)).unwrap();
    image
        .create_plane(Channel::Interleaved, width, height, 8)
        .unwrap();
    let plane = image.planes_mut().interleaved.unwrap();
    let row = width as usize * 4;
    for (target, source) in plane
        .data
        .chunks_mut(plane.stride)
        .zip(stored.as_raw().chunks(row))
    {
        target[..row].copy_from_slice(source);
    }
    let lib = LibHeif::new();
    let mut encoder = lib.encoder_for_format(CompressionFormat::Hevc).unwrap();
    encoder.set_quality(EncoderQuality::Lossy(90)).unwrap();
    let mut options = EncodingOptions::new().unwrap();
    options.set_image_orientation(ImageOrientation::Rotate90Cw);
    let mut context = HeifContext::new().unwrap();
    let handle = context
        .encode_image(&image, &mut encoder, Some(options))
        .unwrap();
    context.add_exif_metadata(&handle, &exif_block(6)).unwrap();
    let path = dir.join("sideways.heic");
    fs::write(&path, context.write_to_bytes().unwrap()).unwrap();
    path
}

fn jpg_exif(path: &Path) -> Option<Metadata> {
    let metadata = Metadata::new_from_vec(&fs::read(path).unwrap(), FileExtension::JPEG).ok()?;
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
async fn heic_with_exif_orientation_is_turned_upright() {
    let dir = tempfile::tempdir().unwrap();
    let input = sideways_heic(dir.path());
    let output = convert(
        &input,
        Format::Jpg,
        OptionValues::default(),
        Settings::default(),
    )
    .await;
    let pixels = decode(&output, Format::Jpg);
    assert_eq!(pixels.dimensions(), (8, 16));
    assert_bands(&pixels, "sideways HEIC to JPG");
    let metadata = jpg_exif(&output).expect("EXIF kept");
    assert_eq!(description(&metadata).as_deref(), Some("Mikasa test"));
    let orientation = metadata.get_tag(&ExifTag::Orientation(Vec::new())).next();
    assert!(matches!(orientation, Some(ExifTag::Orientation(values)) if values == &[1]));
}

#[tokio::test]
async fn heic_and_avif_keep_metadata_unless_turned_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = support::encode(Format::Jpg, &bands(16, 16));
    let mut metadata = Metadata::new();
    metadata.set_tag(ExifTag::ImageDescription("Mikasa test".into()));
    metadata
        .write_to_vec(&mut bytes, FileExtension::JPEG)
        .unwrap();
    let jpg = dir.path().join("photo.jpg");
    fs::write(&jpg, bytes).unwrap();
    let off = Settings {
        keep_metadata: false,
        ..Settings::default()
    };
    for heif in HEIF {
        let kept = convert(&jpg, heif, OptionValues::default(), Settings::default()).await;
        let back = convert(
            &kept,
            Format::Jpg,
            OptionValues::default(),
            Settings::default(),
        )
        .await;
        let metadata = jpg_exif(&back).unwrap_or_else(|| panic!("{heif:?} kept nothing"));
        assert_eq!(description(&metadata).as_deref(), Some("Mikasa test"));
        let dropped = convert(&jpg, heif, OptionValues::default(), off.clone()).await;
        let back = convert(
            &dropped,
            Format::Jpg,
            OptionValues::default(),
            Settings::default(),
        )
        .await;
        assert!(jpg_exif(&back).is_none(), "{heif:?}");
    }
}
