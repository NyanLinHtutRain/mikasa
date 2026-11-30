use super::{codec, pixels};
use image::GenericImageView;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use std::fs;
use std::path::Path;

const LONGEST_SIDE: u32 = 2048;
const QUALITY: u8 = 90;

/// A downscaled upright copy of an image for the editors, with the full image's size.
pub struct ImagePreview {
    pub bytes: Vec<u8>,
    pub format: Format,
    pub width: u32,
    pub height: u32,
}

/// Decodes `input` upright and encodes a copy of at most 2048 px per side: PNG when it has
/// transparency, JPEG otherwise.
pub fn preview(input: &Path, format: Format) -> Result<ImagePreview, OpError> {
    let data = fs::read(input)?;
    let image = super::decode(&data, input, format, None)?;
    let (width, height) = image.dimensions();
    let small = if width.max(height) > LONGEST_SIDE {
        image.thumbnail(LONGEST_SIDE, LONGEST_SIDE)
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
