//! RTFD bundles: `TXT.rtf` plus attachment files that pandoc's RTF reader does not know.
use super::staged_name;
use image::ImageFormat;
use mikasa_core::errors::OpError;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

const ATTACHMENT: &[u8] = b"{{\\NeXTGraphic ";
const HEX: &[u8; 16] = b"0123456789abcdef";

/// Writes the bundle's text to `folder` as RTF, with each image attachment embedded as a picture.
pub(super) fn to_rtf(bundle: &Path, folder: &Path) -> Result<PathBuf, OpError> {
    let rtf = embed_attachments(&fs::read(bundle.join("TXT.rtf"))?, bundle);
    let path = staged_name(bundle, folder, "rtf");
    fs::write(&path, rtf)?;
    Ok(path)
}

fn embed_attachments(rtf: &[u8], bundle: &Path) -> Vec<u8> {
    let mut embedded = Vec::with_capacity(rtf.len());
    let mut rest = rtf;
    while let Some(start) = find(rest, ATTACHMENT) {
        embedded.extend_from_slice(&rest[..start]);
        let group = &rest[start..];
        let end = group_end(group).unwrap_or(group.len());
        let picture = attachment_name(&group[ATTACHMENT.len()..end])
            .and_then(|name| picture(&bundle.join(name)));
        embedded.extend_from_slice(picture.as_deref().unwrap_or(&group[..end]));
        rest = &group[end..];
    }
    embedded.extend_from_slice(rest);
    embedded
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The length of the RTF group that `group` starts with, up to its closing brace.
fn group_end(group: &[u8]) -> Option<usize> {
    let mut depth = 0usize;
    let mut bytes = group.iter().enumerate();
    while let Some((index, byte)) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The attachment's file name, which runs up to its first control word; only files in the bundle itself.
fn attachment_name(group: &[u8]) -> Option<String> {
    let end = group.iter().position(|byte| matches!(byte, b'\\' | b'}'))?;
    let name = std::str::from_utf8(&group[..end]).ok()?.trim();
    let plain = !name.is_empty() && !name.contains(['/', '\\']) && name != "..";
    plain.then(|| name.to_string())
}

/// An RTF picture group for the image at `path`; images other than PNG and JPEG become PNG.
fn picture(path: &Path) -> Option<Vec<u8>> {
    let bytes = fs::read(path).ok()?;
    let (kind, data) = match image::guess_format(&bytes).ok()? {
        ImageFormat::Png => ("pngblip", bytes),
        ImageFormat::Jpeg => ("jpegblip", bytes),
        _ => {
            let mut png = Cursor::new(Vec::new());
            let decoded = image::load_from_memory(&bytes).ok()?;
            decoded.write_to(&mut png, ImageFormat::Png).ok()?;
            ("pngblip", png.into_inner())
        }
    };
    let mut group = format!("{{\\pict\\{kind} ").into_bytes();
    for byte in data {
        group.extend([HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 15)]]);
    }
    group.push(b'}');
    Some(group)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

    #[test]
    fn image_attachments_become_pictures() {
        let bundle = tempfile::tempdir().unwrap();
        fs::write(bundle.path().join("Pasted Graphic.png"), PNG).unwrap();
        let rtf = b"{\\rtf1 A {{\\NeXTGraphic Pasted Graphic.png \\width20 \\height20\n}\xac}B}";
        let embedded = embed_attachments(rtf, bundle.path());
        let expected = b"{\\rtf1 A {\\pict\\pngblip 89504e470d0a1a0a}B}";
        assert_eq!(
            String::from_utf8_lossy(&embedded),
            String::from_utf8_lossy(expected)
        );
    }

    #[test]
    fn missing_or_outside_attachments_stay_as_they_are() {
        let bundle = tempfile::tempdir().unwrap();
        let rtf =
            b"{\\rtf1 {{\\NeXTGraphic gone.png \\width20\n}\xac}{{\\NeXTGraphic ../x.png}\xac}}";
        assert_eq!(embed_attachments(rtf, bundle.path()), rtf);
    }
}
