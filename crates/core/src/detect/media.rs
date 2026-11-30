use crate::catalog::Format;

pub(super) const ASF_HEADER: [u8; 16] = [
    0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C,
];
pub(super) const ASF_VIDEO_MEDIA: [u8; 16] = [
    0xC0, 0xEF, 0x19, 0xBC, 0x4D, 0x5B, 0xCF, 0x11, 0xA8, 0xFD, 0x00, 0x80, 0x5F, 0x5C, 0x44, 0x2B,
];
const TS_SYNC: u8 = 0x47;

pub(super) fn classify(header: &[u8]) -> Option<Format> {
    iso_bmff(header).or_else(|| asf(header))
}

/// MPEG transport streams have a sync byte every 188 bytes (192 in M2TS).
pub(super) fn transport_stream(header: &[u8]) -> Option<Format> {
    let synced = |start: usize, stride: usize| {
        (0..3).all(|i| header.get(start + i * stride) == Some(&TS_SYNC))
    };
    (synced(0, 188) || synced(4, 192)).then_some(Format::Mpeg)
}

fn iso_bmff(header: &[u8]) -> Option<Format> {
    if header.get(4..8)? != b"ftyp" {
        return None;
    }
    let major: &[u8; 4] = header.get(8..12)?.try_into().ok()?;
    let box_len = u32::from_be_bytes(header.get(0..4)?.try_into().ok()?) as usize;
    let compatible = header
        .get(16..box_len.min(header.len()))
        .unwrap_or_default();
    let brands: Vec<&[u8; 4]> = std::iter::once(major)
        .chain(compatible.as_chunks::<4>().0)
        .collect();
    let has = |wanted: &[&[u8; 4]]| brands.iter().any(|b| wanted.iter().any(|w| b == w));

    if has(&[b"crx "]) {
        return Some(Format::Cr3);
    }
    if has(&[b"avif", b"avis"]) {
        return Some(Format::Avif);
    }
    if has(&[
        b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1",
    ]) {
        return Some(Format::Heic);
    }
    brands.iter().find_map(|brand| video_brand(brand, header))
}

fn video_brand(brand: &[u8; 4], header: &[u8]) -> Option<Format> {
    Some(match brand {
        b"qt  " => Format::Mov,
        b"M4V " | b"M4VH" | b"M4VP" => Format::M4v,
        b"M4A " | b"M4B " if contains(header, b"alac") => Format::Alac,
        b"M4A " | b"M4B " => Format::M4a,
        [b'3', b'g', _, _] => Format::ThreeGp,
        b"isom" | b"avc1" | b"dash" | b"mmp4" | b"f4v " => Format::Mp4,
        [b'i', b's', b'o', _] | [b'm', b'p', b'4', _] => Format::Mp4,
        _ => return None,
    })
}

/// ASF holds both WMV and WMA; only video files declare a video stream.
fn asf(header: &[u8]) -> Option<Format> {
    header.starts_with(&ASF_HEADER).then(|| {
        if contains(header, &ASF_VIDEO_MEDIA) {
            Format::Wmv
        } else {
            Format::Wma
        }
    })
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}
