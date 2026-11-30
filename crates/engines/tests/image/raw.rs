use crate::support::{convert, decode, near};
use image::{Rgb, RgbImage};
use mikasa_core::catalog::Format;
use mikasa_core::detect::inspect;
use mikasa_core::operations::OptionValues;
use mikasa_core::settings::Settings;
use rawler::dng::writer::DngWriter;
use rawler::dng::{DNG_VERSION_V1_4, DngCompression};
use rawler::formats::tiff::SRational;
use rawler::imgop::xyz::Illuminant;
use rawler::tags::TiffCommonTag;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
/// D65 XYZ to linear sRGB, so the camera colors in the test file are plain sRGB.
const XYZ_TO_SRGB: [i32; 9] = [32406, -15372, -4986, -9689, 18758, 415, 557, -2040, 10570];
/// A linear RGB DNG, top half red and bottom half blue, with an EXIF orientation.
/// Values stay below white so matrix rounding never pushes them into rawler's highlight clipping.
fn dng(dir: &Path, width: u32, height: u32, orientation: u16) -> PathBuf {
    let pixels = RgbImage::from_fn(width, height, |_, y| {
        Rgb(if y < height / 2 {
            [200, 0, 0]
        } else {
            [0, 0, 200]
        })
    });
    let mut bytes = Cursor::new(Vec::new());
    let mut writer = DngWriter::new(&mut bytes, DNG_VERSION_V1_4).unwrap();
    let matrix = XYZ_TO_SRGB.map(|value| SRational::new(value, 10_000));
    writer.color_matrix(1, Illuminant::D65, matrix);
    let mut frame = writer.subframe_on_root(0);
    frame
        .rgb_image_u8(
            pixels.as_raw(),
            width as usize,
            height as usize,
            DngCompression::Uncompressed,
            1,
        )
        .unwrap();
    frame
        .ifd_mut()
        .add_tag(TiffCommonTag::Orientation, orientation);
    frame.finalize().unwrap();
    writer.close().unwrap();
    let path = dir.join("photo.dng");
    fs::write(&path, bytes.into_inner()).unwrap();
    path
}
#[tokio::test]
async fn dng_develops_to_jpg_and_png() {
    let dir = tempfile::tempdir().unwrap();
    let input = dng(dir.path(), 16, 16, 1);
    assert!(fs::metadata(&input).unwrap().len() < 100 * 1024);
    assert_eq!(inspect(&input).format, Some(Format::Dng));
    for to in [Format::Jpg, Format::Png] {
        let output = convert(&input, to, OptionValues::default(), Settings::default()).await;
        assert_eq!(inspect(&output).format, Some(to), "DNG to {to:?}");
        let pixels = decode(&output, to);
        assert_eq!(pixels.dimensions(), (16, 16), "DNG to {to:?}");
        assert!(near(pixels.get_pixel(8, 2).0, RED, 60), "DNG to {to:?}");
        assert!(near(pixels.get_pixel(8, 13).0, BLUE, 60), "DNG to {to:?}");
    }
}
#[tokio::test]
async fn dng_orientation_is_applied() {
    let dir = tempfile::tempdir().unwrap();
    let input = dng(dir.path(), 16, 8, 6);
    let output = convert(
        &input,
        Format::Png,
        OptionValues::default(),
        Settings::default(),
    )
    .await;
    let pixels = decode(&output, Format::Png);
    assert_eq!(pixels.dimensions(), (8, 16));
    assert!(near(pixels.get_pixel(6, 8).0, RED, 60));
    assert!(near(pixels.get_pixel(1, 8).0, BLUE, 60));
}
