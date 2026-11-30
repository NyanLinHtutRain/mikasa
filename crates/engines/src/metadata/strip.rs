//! Drops metadata blocks from JPEG, PNG and WebP files without touching the pixel data.
use super::failed;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;

/// Which kinds of metadata block to drop.
#[derive(Clone, Copy)]
pub struct Strip {
    pub exif: bool,
    pub xmp: bool,
    /// IPTC, comments, text chunks and embedded previews.
    pub other: bool,
}

impl Strip {
    pub const ALL: Self = Self {
        exif: true,
        xmp: true,
        other: true,
    };

    fn drops(self, block: Block) -> bool {
        match block {
            Block::Exif => self.exif,
            Block::Xmp => self.xmp,
            Block::Other => self.other,
            Block::Keep => false,
        }
    }
}

enum Block {
    Exif,
    Xmp,
    Other,
    /// Image data, color profiles and density.
    Keep,
}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const EXIF_JPEG: &[u8] = b"Exif\0\0";
const XMP_JPEG: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const XMP_JPEG_EXTENDED: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";
/// The text chunk keyword little_exif and ImageMagick store PNG EXIF under.
const EXIF_PNG_TEXT: &[u8] = b"Raw profile type exif\0";
const XMP_PNG: &[u8] = b"XML:com.adobe.xmp\0";
const WEBP_EXIF_FLAG: u8 = 0x08;
const WEBP_XMP_FLAG: u8 = 0x04;

pub fn strip(data: &[u8], format: Format, strip: Strip) -> Result<Vec<u8>, OpError> {
    match format {
        Format::Jpg => jpeg(data, strip),
        Format::Png => png(data, strip),
        Format::Webp => webp(data, strip),
        _ => Err(OpError::Unsupported),
    }
}

fn jpeg(data: &[u8], strip: Strip) -> Result<Vec<u8>, OpError> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return Err(damaged());
    }
    let mut out = data[..2].to_vec();
    let mut at = 2;
    loop {
        let [prefix, marker] = *data.get(at..at + 2).ok_or_else(damaged)? else {
            return Err(damaged());
        };
        if prefix != 0xFF {
            return Err(damaged());
        }
        match marker {
            0xFF => at += 1,
            // Embedded previews (MPF) are whole JPEGs after the primary image's end marker.
            0xD9 if strip.other => {
                out.extend_from_slice(&data[at..at + 2]);
                return Ok(out);
            }
            0xDA if strip.other => {
                let end = scan_end(data, segment_end(data, at)?);
                out.extend_from_slice(&data[at..end]);
                if end == data.len() {
                    return Ok(out);
                }
                at = end;
            }
            0xDA | 0xD9 => {
                out.extend_from_slice(&data[at..]);
                return Ok(out);
            }
            0x01 | 0xD0..=0xD7 => {
                out.extend_from_slice(&data[at..at + 2]);
                at += 2;
            }
            _ => {
                let end = segment_end(data, at)?;
                if !strip.drops(jpeg_block(marker, &data[at + 4..end])) {
                    out.extend_from_slice(&data[at..end]);
                }
                at = end;
            }
        }
    }
}

fn segment_end(data: &[u8], at: usize) -> Result<usize, OpError> {
    let length = data.get(at + 2..at + 4).ok_or_else(damaged)?;
    let end = at + 2 + usize::from(u16::from_be_bytes([length[0], length[1]]));
    if end < at + 4 || end > data.len() {
        return Err(damaged());
    }
    Ok(end)
}

/// Where the entropy-coded data after a scan header ends: the next marker that is not stuffing or a restart.
fn scan_end(data: &[u8], from: usize) -> usize {
    (from..data.len().saturating_sub(1))
        .find(|&i| data[i] == 0xFF && !matches!(data[i + 1], 0x00 | 0xD0..=0xD7))
        .unwrap_or(data.len())
}

fn jpeg_block(marker: u8, payload: &[u8]) -> Block {
    match marker {
        0xE1 if payload.starts_with(EXIF_JPEG) => Block::Exif,
        0xE1 if payload.starts_with(XMP_JPEG) || payload.starts_with(XMP_JPEG_EXTENDED) => {
            Block::Xmp
        }
        // JFIF stays unless it carries a thumbnail; its width and height bytes sit at 12 and 13.
        0xE0 if payload.starts_with(b"JFIF\0") && payload.get(12..14) == Some(&[0, 0]) => {
            Block::Keep
        }
        0xE2 if payload.starts_with(b"ICC_PROFILE\0") => Block::Keep,
        0xEE => Block::Keep,
        0xE0..=0xEF | 0xFE => Block::Other,
        _ => Block::Keep,
    }
}

fn png(data: &[u8], strip: Strip) -> Result<Vec<u8>, OpError> {
    if !data.starts_with(&PNG_SIGNATURE) {
        return Err(damaged());
    }
    let mut out = PNG_SIGNATURE.to_vec();
    let mut at = PNG_SIGNATURE.len();
    while at < data.len() {
        let length = data.get(at..at + 4).ok_or_else(damaged)?;
        let length = u32::from_be_bytes([length[0], length[1], length[2], length[3]]) as usize;
        let chunk = data.get(at..at + 12 + length).ok_or_else(damaged)?;
        let block = match (&chunk[4..8], &chunk[8..8 + length]) {
            (b"eXIf", _) => Block::Exif,
            (b"tEXt" | b"zTXt" | b"iTXt", body) if body.starts_with(EXIF_PNG_TEXT) => Block::Exif,
            (b"iTXt", body) if body.starts_with(XMP_PNG) => Block::Xmp,
            (b"tEXt" | b"zTXt" | b"iTXt" | b"tIME", _) => Block::Other,
            _ => Block::Keep,
        };
        if !strip.drops(block) {
            out.extend_from_slice(chunk);
        }
        at += chunk.len();
    }
    Ok(out)
}

fn webp(data: &[u8], strip: Strip) -> Result<Vec<u8>, OpError> {
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        return Err(damaged());
    }
    let mut body = b"WEBP".to_vec();
    let mut at = 12;
    while at + 8 <= data.len() {
        let size = u32::from_le_bytes([data[at + 4], data[at + 5], data[at + 6], data[at + 7]]);
        let size = size as usize + size as usize % 2;
        let chunk = data.get(at..at + 8 + size).ok_or_else(damaged)?;
        let block = match &chunk[..4] {
            b"EXIF" => Block::Exif,
            b"XMP " => Block::Xmp,
            _ => Block::Keep,
        };
        if !strip.drops(block) {
            body.extend_from_slice(chunk);
        }
        at += chunk.len();
    }
    if body.get(4..8) == Some(b"VP8X") && body.len() > 12 {
        let flag = |on: bool, flag: u8| if on { flag } else { 0 };
        body[12] &= !(flag(strip.exif, WEBP_EXIF_FLAG) | flag(strip.xmp, WEBP_XMP_FLAG));
    }
    let size = u32::try_from(body.len()).map_err(|_| damaged())?;
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

fn damaged() -> OpError {
    failed("the file's structure is damaged")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg_segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let length = u16::try_from(payload.len() + 2).unwrap();
        let mut segment = vec![0xFF, marker];
        segment.extend_from_slice(&length.to_be_bytes());
        segment.extend_from_slice(payload);
        segment
    }

    #[test]
    fn jpeg_keeps_color_and_image_data_and_drops_the_rest() {
        let icc = jpeg_segment(0xE2, b"ICC_PROFILE\0profile");
        let xmp = jpeg_segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0<x/>");
        let scan = [0xFF, 0xDA, 0x00, 0x02, 0x12, 0xFF, 0x00, 0xFF, 0xD9];
        let mut file = vec![0xFF, 0xD8];
        for segment in [
            jpeg_segment(0xE1, b"Exif\0\0data"),
            xmp.clone(),
            icc.clone(),
            jpeg_segment(0xE2, b"MPF\0preview"),
            jpeg_segment(0xED, b"Photoshop 3.0\0iptc"),
            jpeg_segment(0xFE, b"comment"),
        ] {
            file.extend(segment);
        }
        file.extend(scan);
        let mut expected = vec![0xFF, 0xD8];
        expected.extend(icc);
        expected.extend(scan);
        assert_eq!(strip(&file, Format::Jpg, Strip::ALL).unwrap(), expected);
        let only_xmp = Strip {
            exif: false,
            xmp: true,
            other: false,
        };
        let xmp_only = strip(&file, Format::Jpg, only_xmp).unwrap();
        assert_eq!(xmp_only.len(), file.len() - xmp.len());
    }

    #[test]
    fn jpeg_remove_all_drops_previews_after_the_primary_image() {
        let mpf = jpeg_segment(0xE2, b"MPF\0index");
        let mut primary = vec![0xFF, 0xD8];
        primary.extend(&mpf);
        primary.extend([0xFF, 0xDA, 0x00, 0x02, 0x12, 0xFF, 0x00, 0xFF, 0xD0, 0x34]);
        primary.extend(jpeg_segment(0xC4, b"table"));
        primary.extend([0xFF, 0xDA, 0x00, 0x02, 0x56, 0xFF, 0xFF, 0xD9]);
        let mut preview = vec![0xFF, 0xD8];
        preview.extend(jpeg_segment(0xE1, b"Exif\0\0preview"));
        preview.extend([0xFF, 0xDA, 0x00, 0x02, 0x78, 0xFF, 0xD9]);
        let mut file = primary.clone();
        file.extend(&preview);
        let mut expected = vec![0xFF, 0xD8];
        expected.extend(&primary[2 + mpf.len()..]);
        expected.remove(expected.len() - 2);
        let stripped = strip(&file, Format::Jpg, Strip::ALL).unwrap();
        assert_eq!(stripped, expected);
        assert!(!stripped.windows(4).any(|w| w == b"Exif"));
        let only_exif = Strip {
            exif: true,
            xmp: false,
            other: false,
        };
        let edited = strip(&file, Format::Jpg, only_exif).unwrap();
        assert!(edited.ends_with(&preview));
    }

    #[test]
    fn webp_drops_chunks_and_clears_their_flags() {
        let mut file = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x0c\0\0\0\0\0\0\0\0\0".to_vec();
        file.extend(b"VP8L\x01\0\0\0\x2f\0EXIF\x02\0\0\0abXMP \x01\0\0\0x\0");
        let stripped = strip(&file, Format::Webp, Strip::ALL).unwrap();
        assert_eq!(&stripped[12..16], b"VP8X");
        assert_eq!(stripped[20], 0);
        assert_eq!(stripped.len(), 12 + 18 + 10);
        let size = u32::from_le_bytes(stripped[4..8].try_into().unwrap()) as usize;
        assert_eq!(size, stripped.len() - 8);
    }

    #[test]
    fn broken_files_fail_plainly() {
        for format in [Format::Jpg, Format::Png, Format::Webp] {
            assert!(matches!(
                strip(b"not an image", format, Strip::ALL),
                Err(OpError::EngineFailed { .. })
            ));
        }
    }
}
