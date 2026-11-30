//! HEIC and AVIF decode and encode with libheif (libde265, x265 and libaom built in).
use image::{DynamicImage, GenericImageView, RgbImage, RgbaImage};
use libheif_rs::{
    Channel, ColorSpace, CompressionFormat, EncoderQuality, HeifContext, Image, LibHeif, RgbChroma,
};
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use std::error::Error;

type Outcome<T> = Result<T, Box<dyn Error>>;

/// Decodes the primary image, turned upright by the file's rotation and mirror properties.
pub fn decode(data: &[u8]) -> Result<DynamicImage, OpError> {
    read_pixels(data).map_err(failed)
}

/// The primary image's EXIF block as TIFF bytes, without HEIF's 4-byte offset prefix.
pub fn exif(data: &[u8]) -> Option<Vec<u8>> {
    let context = HeifContext::read_from_bytes(data).ok()?;
    let handle = context.primary_image_handle().ok()?;
    let mut ids = [0];
    if handle.metadata_block_ids(&mut ids, b"Exif") == 0 {
        return None;
    }
    let block = handle.metadata(ids[0]).ok()?;
    let offset = u32::from_be_bytes(block.get(..4)?.try_into().ok()?) as usize;
    block.get(4 + offset..).map(<[u8]>::to_vec)
}

/// Encodes an RGB8 or RGBA8 `image` as HEIC or AVIF, adding `exif` (TIFF bytes) when given.
pub fn encode(
    image: &DynamicImage,
    format: Format,
    quality: u8,
    exif: Option<&[u8]>,
) -> Result<Vec<u8>, OpError> {
    write_image(image, format, quality, exif).map_err(failed)
}

fn read_pixels(data: &[u8]) -> Outcome<DynamicImage> {
    let lib = LibHeif::new();
    let context = HeifContext::read_from_bytes(data)?;
    let handle = context.primary_image_handle()?;
    let alpha = handle.has_alpha_channel();
    let chroma = if alpha {
        RgbChroma::Rgba
    } else {
        RgbChroma::Rgb
    };
    let decoded = lib.decode(&handle, ColorSpace::Rgb(chroma), None)?;
    let plane = decoded
        .planes()
        .interleaved
        .ok_or("libheif returned no interleaved pixels")?;
    let row = plane.width as usize * if alpha { 4 } else { 3 };
    let pixels: Vec<u8> = plane
        .data
        .chunks(plane.stride)
        .take(plane.height as usize)
        .flat_map(|line| &line[..row])
        .copied()
        .collect();
    let (width, height) = (plane.width, plane.height);
    let image = if alpha {
        RgbaImage::from_raw(width, height, pixels).map(DynamicImage::ImageRgba8)
    } else {
        RgbImage::from_raw(width, height, pixels).map(DynamicImage::ImageRgb8)
    };
    Ok(image.ok_or("libheif returned a short pixel buffer")?)
}

fn write_image(
    image: &DynamicImage,
    format: Format,
    quality: u8,
    exif: Option<&[u8]>,
) -> Outcome<Vec<u8>> {
    let (pixels, chroma, channels) = match image {
        DynamicImage::ImageRgb8(pixels) => (pixels.as_raw(), RgbChroma::Rgb, 3),
        DynamicImage::ImageRgba8(pixels) => (pixels.as_raw(), RgbChroma::Rgba, 4),
        _ => return Err("unexpected pixel layout for HEIF".into()),
    };
    let (width, height) = image.dimensions();
    let mut heif_image = Image::new(width, height, ColorSpace::Rgb(chroma))?;
    heif_image.create_plane(Channel::Interleaved, width, height, 8)?;
    let plane = heif_image
        .planes_mut()
        .interleaved
        .ok_or("libheif created no interleaved plane")?;
    let row = width as usize * channels;
    for (target, source) in plane.data.chunks_mut(plane.stride).zip(pixels.chunks(row)) {
        target[..row].copy_from_slice(source);
    }
    let compression = match format {
        Format::Avif => CompressionFormat::Av1,
        _ => CompressionFormat::Hevc,
    };
    let lib = LibHeif::new();
    let mut encoder = lib.encoder_for_format(compression)?;
    encoder.set_quality(EncoderQuality::Lossy(quality))?;
    let mut context = HeifContext::new()?;
    let handle = context.encode_image(&heif_image, &mut encoder, None)?;
    if let Some(exif) = exif {
        context.add_exif_metadata(&handle, exif)?;
    }
    Ok(context.write_to_bytes()?)
}

fn failed(error: Box<dyn Error>) -> OpError {
    OpError::EngineFailed {
        engine: "libheif".into(),
        details: error.to_string(),
    }
}
