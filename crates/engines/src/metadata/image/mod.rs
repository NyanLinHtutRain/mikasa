//! The image backend: EXIF through little_exif, XMP and other blocks dropped by [`strip`].
mod tags;

use super::changes::{Changes, Date};
use super::failed;
use super::strip::{Strip, strip};
use crate::image::exif;
use little_exif::exif_tag::ExifTag;
use little_exif::ifd::ExifTagGroup;
use little_exif::metadata::Metadata;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;

pub const FORMATS: [Format; 3] = [Format::Jpg, Format::Png, Format::Webp];
const XP_TITLE: u16 = 0x9c9b;

/// The EXIF fields of `data` as `Group: Field` rows, in group order.
pub fn view(data: &[u8], format: Format) -> Vec<(String, String)> {
    let Some(metadata) = read(data, format) else {
        return Vec::new();
    };
    let endian = metadata.get_endian();
    let mut rows: Vec<_> = metadata
        .get_ifds()
        .iter()
        .filter(|ifd| ifd.get_generic_ifd_nr() == 0)
        .flat_map(|ifd| ifd.get_tags().iter().map(|tag| (ifd.get_ifd_type(), tag)))
        .filter_map(|(ifd, tag)| tags::row(tag, ifd, &endian))
        .collect();
    rows.sort_by_key(|row| row.0);
    rows.into_iter()
        .map(|(group, name, value)| (format!("{}: {name}", group.label()), value))
        .collect()
}

/// `data` with the EXIF fields `changes` names set, keeping the pixels as they are.
pub fn edit(data: &[u8], format: Format, changes: &Changes) -> Result<Vec<u8>, OpError> {
    let mut metadata = read(data, format).unwrap_or_default();
    if let Some(title) = &changes.title {
        let utf16 = title.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
        let tag = ExifTag::UnknownINT8U(utf16.collect(), XP_TITLE, ExifTagGroup::GENERIC);
        metadata.set_tag(tag);
    }
    if let Some(author) = &changes.author {
        metadata.set_tag(ExifTag::Artist(author.clone()));
    }
    if let Some(date) = changes.date {
        metadata.set_tag(ExifTag::DateTimeOriginal(exif_date(date)));
    }
    if let Some(description) = &changes.description {
        metadata.set_tag(ExifTag::ImageDescription(description.clone()));
    }
    if let Some(copyright) = &changes.copyright {
        metadata.set_tag(ExifTag::Copyright(copyright.clone()));
    }
    if changes.remove_gps {
        remove_gps(&mut metadata);
    }
    // The old EXIF block goes first because little_exif misplaces bytes when it replaces one in a WebP.
    let old = Strip {
        exif: true,
        xmp: changes.remove_gps,
        other: false,
    };
    let mut bytes = strip(data, format, old)?;
    if !exif::write(&metadata, &mut bytes, format, size(data, format)) {
        return Err(failed("little_exif could not write the EXIF block"));
    }
    Ok(bytes)
}

pub fn remove(data: &[u8], format: Format) -> Result<Vec<u8>, OpError> {
    strip(data, format, Strip::ALL)
}

/// The EXIF block, read from a copy without the other blocks, since little_exif stops at an XMP block before it.
fn read(data: &[u8], format: Format) -> Option<Metadata> {
    let exif_only = Strip {
        exif: false,
        ..Strip::ALL
    };
    exif::load(&strip(data, format, exif_only).ok()?, format)
}

fn remove_gps(metadata: &mut Metadata) {
    let gps: Vec<u16> = metadata
        .get_ifds()
        .iter()
        .filter(|ifd| ifd.get_ifd_type() == ExifTagGroup::GPS)
        .flat_map(|ifd| ifd.get_tags().iter().map(ExifTag::as_u16))
        .collect();
    for tag in gps {
        metadata.remove_tag_by_hex_group(tag, ExifTagGroup::GPS);
    }
    metadata.remove_tag(ExifTag::GPSInfo(Vec::new()));
}

fn exif_date(date: Date) -> String {
    let Date {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = date;
    format!("{year:04}:{month:02}:{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// Pixel size, needed only to tag a simple WebP.
fn size(data: &[u8], format: Format) -> (u32, u32) {
    match format {
        Format::Webp => webp::BitstreamFeatures::new(data)
            .map_or((0, 0), |features| (features.width(), features.height())),
        _ => (0, 0),
    }
}
