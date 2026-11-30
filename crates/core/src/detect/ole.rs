use std::path::Path;

use super::Sniff;
use crate::catalog::Format;

const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// Tells legacy Office files apart by the streams inside the compound file.
pub(super) fn classify(path: &Path, header: &[u8]) -> Option<Sniff> {
    if !header.starts_with(&SIGNATURE) {
        return None;
    }
    let file = cfb::open(path).ok()?;
    Some(if file.is_stream("/PowerPoint Document") {
        Sniff::Found(Format::Ppt)
    } else if file.is_stream("/Workbook") || file.is_stream("/Book") {
        Sniff::Found(Format::Xls)
    } else {
        Sniff::Unsupported
    })
}
