use super::{exif, failed};
use crate::{heif, raw};
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader};
use little_exif::metadata::Metadata;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use std::io::Cursor;
use webp::{AnimDecoder, BitstreamFeatures, Decoder, Encoder};
/// Decodes the first frame of `data`, turned upright from its EXIF orientation.
pub fn decode(data: &[u8], format: Format) -> Result<DynamicImage, OpError> {
    let (mut image, orientation) = match format {
        Format::Webp => decode_webp(data)?,
        Format::Heic | Format::Avif => (heif::decode(data)?, Orientation::NoTransforms),
        format if raw::FORMATS.contains(&format) => raw::decode(data)?,
        _ => decode_with_image(data, image_format(format))?,
    };
    image.apply_orientation(orientation);
    Ok(image)
}
/// Encodes `image` as `format`, carrying `metadata` where the format can store it.
pub fn encode(
    image: &DynamicImage,
    format: Format,
    quality: u8,
    metadata: Option<&Metadata>,
) -> Result<Vec<u8>, OpError> {
    let mut bytes = match format {
        Format::Webp => encode_webp(image, quality)?,
        Format::Heic | Format::Avif => {
            let tiff = metadata.and_then(exif::tiff);
            return heif::encode(image, format, quality, tiff.as_deref());
        }
        _ => encode_with_image(image, format, quality)?,
    };
    if let Some(metadata) = metadata {
        // A failed write keeps the image valid without metadata.
        exif::write(metadata, &mut bytes, format, image.dimensions());
    }
    Ok(bytes)
}

fn encode_with_image(
    image: &DynamicImage,
    format: Format,
    quality: u8,
) -> Result<Vec<u8>, OpError> {
    let mut bytes = Vec::new();
    match format {
        Format::Jpg => image.write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, quality)),
        other => image.write_to(&mut Cursor::new(&mut bytes), image_format(other)),
    }
    .map_err(failed)?;
    Ok(bytes)
}
fn image_format(format: Format) -> ImageFormat {
    match format {
        Format::Jpg => ImageFormat::Jpeg,
        Format::Webp => ImageFormat::WebP,
        Format::Tiff => ImageFormat::Tiff,
        Format::Bmp => ImageFormat::Bmp,
        Format::Gif => ImageFormat::Gif,
        _ => ImageFormat::Png,
    }
}
fn decode_with_image(
    data: &[u8],
    format: ImageFormat,
) -> Result<(DynamicImage, Orientation), OpError> {
    let mut decoder = ImageReader::with_format(Cursor::new(data), format)
        .into_decoder()
        .map_err(failed)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let image = DynamicImage::from_decoder(decoder).map_err(failed)?;
    Ok((image, orientation))
}
fn decode_webp(data: &[u8]) -> Result<(DynamicImage, Orientation), OpError> {
    let features = BitstreamFeatures::new(data).ok_or_else(|| failed("not a WebP image"))?;
    let image = if features.has_animation() {
        let animation = AnimDecoder::new(data).decode().map_err(failed)?;
        let frame = animation
            .get_frame(0)
            .ok_or_else(|| failed("the animation has no frames"))?;
        DynamicImage::from(&frame)
    } else {
        Decoder::new(data)
            .decode()
            .ok_or_else(|| failed("the WebP image could not be decoded"))?
            .to_image()
    };
    let orientation = exif::orientation(data, Format::Webp)
        .and_then(Orientation::from_exif)
        .unwrap_or(Orientation::NoTransforms);
    Ok((image, orientation))
}
fn encode_webp(image: &DynamicImage, quality: u8) -> Result<Vec<u8>, OpError> {
    let (width, height) = (image.width(), image.height());
    let memory = match image {
        DynamicImage::ImageRgba8(pixels) => Encoder::from_rgba(pixels, width, height),
        DynamicImage::ImageRgb8(pixels) => Encoder::from_rgb(pixels, width, height),
        _ => return Err(failed("unexpected pixel layout for WebP")),
    }
    .encode_simple(false, f32::from(quality))
    .map_err(|error| failed(format!("{error:?}")))?;
    Ok(memory.to_vec())
}
