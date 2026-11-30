use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::catalog::{Family, Format};

mod container;
mod media;
mod ole;
mod text;
mod tiff;

#[cfg(test)]
mod tests;

const HEADER_LEN: u64 = 64 * 1024;
const UNREADABLE: &str =
    "The file could not be read. Check that it still exists and that you can open it.";
const EMPTY: &str = "The file is empty.";
const UNSUPPORTED: &str = "This file type is not supported.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub path: PathBuf,
    pub name: String,
    #[specta(type = f64)]
    pub size: u64,
    pub format: Option<Format>,
    pub family: Option<Family>,
    pub is_dir: bool,
    /// Why `format` is `None` for a file, in a sentence for the user.
    pub reason: Option<String>,
}

enum Sniff {
    Found(Format),
    Unsupported,
}

/// Identifies a file or folder from its content first and its extension second.
pub fn inspect(path: &Path) -> FileInfo {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut info = FileInfo {
        path: path.to_path_buf(),
        name,
        size: 0,
        format: None,
        family: None,
        is_dir: false,
        reason: None,
    };
    let detected = match fs::metadata(path) {
        Err(_) => Err(UNREADABLE.to_string()),
        Ok(meta) if meta.is_dir() => {
            info.is_dir = true;
            Ok(folder_format(path, &info.name))
        }
        Ok(meta) => {
            info.size = meta.len();
            file_format(path, &info.name).map(Some)
        }
    };
    match detected {
        Ok(format) => {
            info.format = format;
            info.family = format.map(Format::family);
        }
        Err(reason) => info.reason = Some(reason),
    }
    info
}

fn folder_format(path: &Path, name: &str) -> Option<Format> {
    let is_rtfd = Format::from_file_name(name) == Some(Format::Rtfd);
    (is_rtfd && path.join("TXT.rtf").is_file()).then_some(Format::Rtfd)
}

fn file_format(path: &Path, name: &str) -> Result<Format, String> {
    let header = read_header(path).map_err(|_| UNREADABLE.to_string())?;
    if header.is_empty() {
        return Err(EMPTY.to_string());
    }
    let claimed = Format::from_file_name(name);
    match sniff(path, &header, claimed) {
        Some(Sniff::Found(format)) => Ok(format),
        Some(Sniff::Unsupported) => Err(UNSUPPORTED.to_string()),
        None => Err(match (claimed, Path::new(name).extension()) {
            (Some(_), Some(ext)) => format!(
                "The file content does not match its .{} extension.",
                ext.to_string_lossy().to_ascii_lowercase()
            ),
            _ => UNSUPPORTED.to_string(),
        }),
    }
}

fn read_header(path: &Path) -> io::Result<Vec<u8>> {
    let mut header = Vec::new();
    File::open(path)?
        .take(HEADER_LEN)
        .read_to_end(&mut header)?;
    Ok(header)
}

fn sniff(path: &Path, header: &[u8], claimed: Option<Format>) -> Option<Sniff> {
    let container = container::classify(path, header).or_else(|| ole::classify(path, header));
    if container.is_some() {
        return container;
    }
    media::classify(header)
        .or_else(|| tiff::classify(header))
        .or_else(|| gzip(header))
        .or_else(|| infer_format(header))
        .or_else(|| text::classify(header, claimed))
        .or_else(|| media::transport_stream(header))
        .map(Sniff::Found)
}

fn gzip(header: &[u8]) -> Option<Format> {
    if !header.starts_with(&[0x1F, 0x8B]) {
        return None;
    }
    let mut block = Vec::new();
    // The header is cut off mid-stream, so a read error after the first block is expected.
    let _ = GzDecoder::new(header).take(512).read_to_end(&mut block);
    let is_tar = block.get(257..262) == Some(b"ustar".as_slice());
    Some(if is_tar { Format::TarGz } else { Format::Gz })
}

fn infer_format(header: &[u8]) -> Option<Format> {
    let format = Format::from_mime(infer::get(header)?.mime_type())?;
    // infer matches BMP on two ASCII bytes, so text starting with "BM" needs a real DIB header.
    (format != Format::Bmp || has_dib_header(header)).then_some(format)
}

fn has_dib_header(header: &[u8]) -> bool {
    header
        .get(14..18)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .is_some_and(|size| matches!(size, 12 | 16 | 40 | 52 | 56 | 64 | 108 | 124))
}
