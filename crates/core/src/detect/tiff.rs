use crate::catalog::Format;

const TAG_MAKE: u16 = 0x010F;
const TAG_DNG_VERSION: u16 = 0xC612;
const ENTRY_LEN: usize = 12;

/// TIFF and the camera RAW formats built on it.
pub(super) fn classify(header: &[u8]) -> Option<Format> {
    if header.starts_with(b"FUJIFILMCCD-RAW") {
        return Some(Format::Raf);
    }
    let little = match header.get(0..4)? {
        b"IIRO" | b"IIRS" | b"MMOR" => return Some(Format::Orf),
        b"IIU\0" => return Some(Format::Rw2),
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    if header.get(8..10) == Some(b"CR".as_slice()) {
        return Some(Format::Cr2);
    }
    let ifd = Ifd {
        data: header,
        little,
    };
    Some(ifd.classify().unwrap_or(Format::Tiff))
}

struct Ifd<'a> {
    data: &'a [u8],
    little: bool,
}

impl Ifd<'_> {
    fn classify(&self) -> Option<Format> {
        let start = self.u32(4)? as usize;
        let count = self.u16(start)? as usize;
        let mut make = None;
        for i in 0..count {
            let entry = start + 2 + i * ENTRY_LEN;
            match self.u16(entry)? {
                TAG_DNG_VERSION => return Some(Format::Dng),
                TAG_MAKE => make = self.ascii(entry),
                _ => {}
            }
        }
        let make = make?.to_ascii_uppercase();
        let by = |vendor: &str| make.starts_with(vendor.as_bytes());
        if by("NIKON") {
            Some(Format::Nef)
        } else if by("SONY") {
            Some(Format::Arw)
        } else if by("PENTAX") || by("RICOH") {
            Some(Format::Pef)
        } else if by("SAMSUNG") {
            Some(Format::Srw)
        } else {
            None
        }
    }

    fn ascii(&self, entry: usize) -> Option<&[u8]> {
        let len = self.u32(entry + 4)? as usize;
        let start = if len <= 4 {
            entry + 8
        } else {
            self.u32(entry + 8)? as usize
        };
        self.data.get(start..start.checked_add(len)?)
    }

    fn u16(&self, at: usize) -> Option<u16> {
        let bytes = self.data.get(at..at + 2)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let bytes = self.data.get(at..at + 4)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }
}
