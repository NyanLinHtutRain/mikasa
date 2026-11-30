use crate::heif;
use little_exif::exif_tag::ExifTag;
use little_exif::filetype::FileExtension;
use little_exif::metadata::Metadata;
use mikasa_core::catalog::Format;
/// Containers little_exif reads and writes; HEIC and AVIF go through libheif, others carry none.
fn container(format: Format) -> Option<FileExtension> {
    match format {
        Format::Jpg => Some(FileExtension::JPEG),
        Format::Png => Some(FileExtension::PNG {
            as_zTXt_chunk: false,
        }),
        Format::Webp => Some(FileExtension::WEBP),
        _ => None,
    }
}
/// The EXIF block of `data`, with its orientation reset because decoding already applied it.
pub fn read(data: &[u8], format: Format) -> Option<Metadata> {
    let mut metadata = load(data, format)?;
    if orientation_of(&metadata).is_some() {
        metadata.set_tag(ExifTag::Orientation(vec![1]));
    }
    Some(metadata)
}
pub fn orientation(data: &[u8], format: Format) -> Option<u8> {
    orientation_of(&load(data, format)?)
}
/// The EXIF block as TIFF bytes, the form HEIC and AVIF store it in.
pub fn tiff(metadata: &Metadata) -> Option<Vec<u8>> {
    metadata.encode().ok()
}

/// Adds `metadata` to the encoded `bytes`; on failure the output stays valid without it.
pub fn write(metadata: &Metadata, bytes: &mut Vec<u8>, format: Format, size: (u32, u32)) {
    let Some(container) = container(format) else {
        return;
    };
    let mut tagged = bytes.clone();
    if format == Format::Webp {
        extend_webp(&mut tagged, size);
    }
    if metadata.write_to_vec(&mut tagged, container).is_ok() {
        *bytes = tagged;
    }
}
/// Moves a simple lossy WebP into the extended layout, the only one little_exif can tag.
fn extend_webp(bytes: &mut Vec<u8>, (width, height): (u32, u32)) {
    let Ok(riff_size) = u32::try_from(bytes.len() + 10) else {
        return;
    };
    if bytes.get(12..16) != Some(b"VP8 ") || width == 0 || height == 0 {
        return;
    }
    let mut chunk = Vec::with_capacity(18);
    chunk.extend_from_slice(b"VP8X");
    chunk.extend_from_slice(&10u32.to_le_bytes());
    chunk.extend_from_slice(&[0; 4]);
    chunk.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    chunk.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    bytes.splice(12..12, chunk);
    bytes[4..8].copy_from_slice(&riff_size.to_le_bytes());
}
fn load(data: &[u8], format: Format) -> Option<Metadata> {
    let metadata = match format {
        Format::Heic | Format::Avif => {
            Metadata::new_from_vec(&heif::exif(data)?, FileExtension::TIFF).ok()?
        }
        _ => Metadata::new_from_vec(&data.to_vec(), container(format)?).ok()?,
    };
    let has_tags = metadata
        .get_ifds()
        .iter()
        .any(|ifd| !ifd.get_tags().is_empty());
    has_tags.then_some(metadata)
}
fn orientation_of(metadata: &Metadata) -> Option<u8> {
    match metadata.get_tag(&ExifTag::Orientation(Vec::new())).next()? {
        ExifTag::Orientation(values) => values.first().and_then(|value| u8::try_from(*value).ok()),
        _ => None,
    }
}
