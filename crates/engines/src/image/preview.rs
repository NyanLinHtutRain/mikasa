use super::{codec, pixels};
use image::GenericImageView;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use std::fs;
use std::path::Path;

const QUALITY: u8 = 90;

/// A downscaled upright copy of an image for previews, with the full image's size.
pub struct ImagePreview {
    pub bytes: Vec<u8>,
    pub format: Format,
    pub width: u32,
    pub height: u32,
}

/// Decodes `input` upright and encodes a copy of at most `longest_side` px per side: PNG when
/// it has transparency, JPEG otherwise.
pub fn preview(input: &Path, format: Format, longest_side: u32) -> Result<ImagePreview, OpError> {
    let data = fs::read(input)?;
    let image = super::decode(&data, input, format, None)?;
    let (width, height) = image.dimensions();
    let small = if width.max(height) > longest_side {
        image.thumbnail(longest_side, longest_side)
    } else {
        image
    };
    let format = if small.color().has_alpha() {
        Format::Png
    } else {
        Format::Jpg
    };
    let bytes = codec::encode(&pixels::prepare(small, format, None), format, QUALITY, None)?;
    Ok(ImagePreview {
        bytes,
        format,
        width,
        height,
    })
}
