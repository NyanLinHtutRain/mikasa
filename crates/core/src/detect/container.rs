use std::fs::File;
use std::io::Read;
use std::path::Path;

use zip::ZipArchive;

use super::Sniff;
use crate::catalog::Format;

/// Tells ZIP-based formats apart by their entry list.
pub(super) fn classify(path: &Path, header: &[u8]) -> Option<Sniff> {
    if !(header.starts_with(b"PK\x03\x04") || header.starts_with(b"PK\x05\x06")) {
        return None;
    }
    let mut archive = ZipArchive::new(File::open(path).ok()?).ok()?;
    if let Some(format) = declared_mimetype(&mut archive) {
        return Some(Sniff::Found(format));
    }
    let names: Vec<String> = archive
        .file_names()
        .filter_map(Result::ok)
        .map(|name| name.into_owned())
        .collect();
    Some(from_entries(&names))
}

/// ODF and EPUB store their MIME type uncompressed in a `mimetype` entry.
fn declared_mimetype(archive: &mut ZipArchive<File>) -> Option<Format> {
    let mut mime = String::new();
    archive
        .by_name("mimetype")
        .ok()?
        .take(128)
        .read_to_string(&mut mime)
        .ok()?;
    Format::from_mime(mime.trim())
        .filter(|f| matches!(f, Format::Odt | Format::Ods | Format::Odp | Format::Epub))
}

fn from_entries(names: &[String]) -> Sniff {
    let any = |matches: &dyn Fn(&str) -> bool| names.iter().any(|n| matches(n));
    let found = if any(&|n| n.starts_with("word/")) {
        Format::Docx
    } else if any(&|n| n.starts_with("xl/")) {
        Format::Xlsx
    } else if any(&|n| n.starts_with("ppt/")) {
        Format::Pptx
    } else if any(&|n| is_iwa(n, "Slide") || is_iwa(n, "MasterSlide")) {
        Format::Keynote
    } else if any(&|n| is_iwa(n, "CalculationEngine")) {
        return Sniff::Unsupported;
    } else if any(&|n| n == "Index/Document.iwa") {
        Format::Pages
    } else {
        Format::Zip
    };
    Sniff::Found(found)
}

fn is_iwa(name: &str, prefix: &str) -> bool {
    name.strip_prefix("Index/")
        .and_then(|rest| rest.strip_prefix(prefix))
        .is_some_and(|rest| rest.ends_with(".iwa"))
}
