use crate::image::exif;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::{DynamicImage, GenericImageView};
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use pdf_writer::Filter;
use std::fs;
use std::io::Write;
use std::path::Path;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Gray,
    Rgb,
}
/// An image ready to be stored as a PDF image object.
pub struct Embedded {
    /// Stored pixel size, before `orientation` is applied.
    pub width: u32,
    pub height: u32,
    pub color: Color,
    pub filter: Filter,
    pub data: Vec<u8>,
    /// Flate-compressed 8-bit alpha, only when some pixel is not opaque.
    pub alpha: Option<Vec<u8>>,
    /// EXIF orientation the page still has to apply; 1 is upright.
    pub orientation: u8,
}
impl Embedded {
    /// Width and height as the image is shown.
    pub fn upright_size(&self) -> (u32, u32) {
        if self.orientation >= 5 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }
}
/// Reads `input`; JPEG data is kept as is, other images are decoded upright and compressed losslessly.
pub fn load(input: &Path, from: Format, svg_width: Option<u32>) -> Result<Embedded, OpError> {
    let data = fs::read(input)?;
    if from == Format::Jpg
        && let Some(header) = jpeg_header(&data)
    {
        let orientation = exif::orientation(&data, Format::Jpg)
            .filter(|value| (1..=8).contains(value))
            .unwrap_or(1);
        return Ok(Embedded {
            width: header.width,
            height: header.height,
            color: header.color,
            filter: Filter::DctDecode,
            data,
            alpha: None,
            orientation,
        });
    }
    let decoded = crate::image::decode(&data, input, from, svg_width)?;
    pixels(&decoded)
}
fn pixels(image: &DynamicImage) -> Result<Embedded, OpError> {
    let (width, height) = image.dimensions();
    let (color, raw) = if image.color().has_color() {
        (Color::Rgb, image.to_rgb8().into_raw())
    } else {
        (Color::Gray, image.to_luma8().into_raw())
    };
    let alpha = if image.color().has_alpha() {
        let alpha: Vec<u8> = image.to_rgba8().pixels().map(|pixel| pixel.0[3]).collect();
        let opaque = alpha.iter().all(|value| *value == u8::MAX);
        (!opaque).then(|| deflate(&alpha)).transpose()?
    } else {
        None
    };
    Ok(Embedded {
        width,
        height,
        color,
        filter: Filter::FlateDecode,
        data: deflate(&raw)?,
        alpha,
        orientation: 1,
    })
}
fn deflate(bytes: &[u8]) -> Result<Vec<u8>, OpError> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes)?;
    Ok(encoder.finish()?)
}
#[derive(Debug, PartialEq, Eq)]
struct JpegHeader {
    width: u32,
    height: u32,
    color: Color,
}
/// The frame header of an 8-bit baseline or progressive gray or RGB JPEG, the kinds every
/// PDF reader decodes; `None` for other JPEGs, which are re-encoded instead.
fn jpeg_header(data: &[u8]) -> Option<JpegHeader> {
    if data.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut at = 2;
    loop {
        if *data.get(at)? != 0xFF {
            return None;
        }
        let marker = *data.get(at + 1)?;
        at += if marker == 0xFF { 1 } else { 2 };
        if matches!(marker, 0xFF | 0x01 | 0xD0..=0xD7) {
            continue;
        }
        let length = usize::from(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]));
        match marker {
            0xC0..=0xC2 => {
                let frame: [u8; 6] = data.get(at + 2..at + 8)?.try_into().ok()?;
                let [
                    precision,
                    height_high,
                    height_low,
                    width_high,
                    width_low,
                    components,
                ] = frame;
                let height = u32::from(u16::from_be_bytes([height_high, height_low]));
                let width = u32::from(u16::from_be_bytes([width_high, width_low]));
                let color = match components {
                    1 => Color::Gray,
                    3 => Color::Rgb,
                    _ => return None,
                };
                let usable = precision == 8 && width > 0 && height > 0;
                return usable.then_some(JpegHeader {
                    width,
                    height,
                    color,
                });
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xDA | 0xD9 => return None,
            _ => at += length,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::jpeg::JpegEncoder;
    use image::{GrayImage, RgbImage};
    fn jpeg(image: &DynamicImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        image
            .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 90))
            .unwrap();
        bytes
    }
    #[test]
    fn reads_the_frame_header_of_gray_and_color_jpegs() {
        let color = jpeg(&DynamicImage::ImageRgb8(RgbImage::new(12, 7)));
        let expected = JpegHeader {
            width: 12,
            height: 7,
            color: Color::Rgb,
        };
        assert_eq!(jpeg_header(&color), Some(expected));
        let gray = jpeg(&DynamicImage::ImageLuma8(GrayImage::new(3, 5)));
        assert_eq!(
            jpeg_header(&gray).map(|header| header.color),
            Some(Color::Gray)
        );
    }
    #[test]
    fn rejects_lossless_and_broken_jpegs() {
        let mut lossless = jpeg(&DynamicImage::ImageRgb8(RgbImage::new(4, 4)));
        let frame = lossless
            .windows(2)
            .position(|pair| pair == [0xFF, 0xC0])
            .unwrap();
        lossless[frame + 1] = 0xC3;
        assert_eq!(jpeg_header(&lossless), None);
        assert_eq!(jpeg_header(&[0xFF, 0xD8, 0xFF]), None);
        assert_eq!(jpeg_header(b"not a jpeg"), None);
    }
    #[test]
    fn table_segments_before_the_frame_header_are_skipped() {
        let mut bytes = vec![0xFF, 0xD8];
        for marker in [0xC4, 0xC8, 0xCC] {
            bytes.extend([0xFF, marker, 0x00, 0x03, 0x00]);
        }
        bytes.extend(&jpeg(&DynamicImage::ImageRgb8(RgbImage::new(6, 2)))[2..]);
        let header = jpeg_header(&bytes).map(|header| (header.width, header.height));
        assert_eq!(header, Some((6, 2)));
    }
    #[test]
    fn opaque_alpha_is_dropped() {
        let opaque = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            2,
            2,
            image::Rgba([1, 2, 3, 255]),
        ));
        assert!(pixels(&opaque).unwrap().alpha.is_none());
        let clear = DynamicImage::ImageLumaA8(image::GrayAlphaImage::new(2, 2));
        let embedded = pixels(&clear).unwrap();
        assert_eq!(embedded.color, Color::Gray);
        assert!(embedded.alpha.is_some());
    }
}
