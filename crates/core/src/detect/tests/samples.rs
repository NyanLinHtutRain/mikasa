use std::fs;
use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use tempfile::TempDir;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::catalog::Format;
use crate::detect::media::{ASF_HEADER, ASF_VIDEO_MEDIA};

pub(super) fn padded(mut bytes: Vec<u8>, len: usize) -> Vec<u8> {
    bytes.resize(len.max(bytes.len()), 0);
    bytes
}

pub(super) fn riff(kind: &[u8; 4]) -> Vec<u8> {
    padded(
        [b"RIFF".as_slice(), &[36, 0, 0, 0], kind, b"fmt "].concat(),
        44,
    )
}

pub(super) fn ftyp(major: &[u8; 4], compatible: &[&[u8; 4]]) -> Vec<u8> {
    let len = 16 + 4 * compatible.len() as u32;
    let mut bytes = [len.to_be_bytes().as_slice(), b"ftyp", major, &[0; 4]].concat();
    compatible.iter().for_each(|b| bytes.extend_from_slice(*b));
    bytes.extend_from_slice(b"\0\0\0\x08free");
    bytes
}

pub(super) fn tiff(make: Option<&str>, dng: bool) -> Vec<u8> {
    let mut entries: Vec<[u8; 12]> = Vec::new();
    let mut extra = Vec::new();
    let entry_count = usize::from(make.is_some()) + usize::from(dng);
    let data_start = 8 + 2 + entry_count * 12 + 4;
    if let Some(make) = make {
        let value = [make.as_bytes(), b"\0"].concat();
        let mut entry = [0u8; 12];
        entry[0..2].copy_from_slice(&0x010Fu16.to_le_bytes());
        entry[2..4].copy_from_slice(&2u16.to_le_bytes());
        entry[4..8].copy_from_slice(&(value.len() as u32).to_le_bytes());
        entry[8..12].copy_from_slice(&(data_start as u32).to_le_bytes());
        entries.push(entry);
        extra = value;
    }
    if dng {
        let mut entry = [0u8; 12];
        entry[0..2].copy_from_slice(&0xC612u16.to_le_bytes());
        entry[2..4].copy_from_slice(&1u16.to_le_bytes());
        entry[4..8].copy_from_slice(&4u32.to_le_bytes());
        entry[8..12].copy_from_slice(&[1, 4, 0, 0]);
        entries.push(entry);
    }
    let mut bytes = [b"II*\0".as_slice(), &8u32.to_le_bytes()].concat();
    bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    entries.iter().for_each(|e| bytes.extend_from_slice(e));
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&extra);
    bytes
}

pub(super) fn asf(video: bool) -> Vec<u8> {
    let mut bytes = ASF_HEADER.to_vec();
    bytes.extend_from_slice(&[0; 14]);
    if video {
        bytes.extend_from_slice(&ASF_VIDEO_MEDIA);
    }
    bytes
}

pub(super) fn ogg(codec_header: &[u8]) -> Vec<u8> {
    padded(
        [padded(b"OggS\0\x02".to_vec(), 28).as_slice(), codec_header].concat(),
        64,
    )
}

pub(super) fn tar(name: &str) -> Vec<u8> {
    let mut block = padded(name.as_bytes().to_vec(), 512);
    block[257..263].copy_from_slice(b"ustar\0");
    padded(block, 1024)
}

pub(super) fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).expect("gzip");
    encoder.finish().expect("gzip")
}

pub(super) fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, content) in entries {
        writer.start_file(*name, stored).expect("zip entry");
        writer.write_all(content).expect("zip entry");
    }
    writer.finish().expect("zip").into_inner()
}

pub(super) fn ole(stream: &str) -> Vec<u8> {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("ole");
    let mut file = cfb::create(&path).expect("cfb");
    file.create_stream(stream)
        .and_then(|mut s| s.write_all(&[1, 2, 3]))
        .expect("cfb stream");
    file.flush().expect("cfb flush");
    fs::read(path).expect("read cfb")
}

pub(super) fn samples() -> Vec<(&'static str, Vec<u8>, Format)> {
    use Format::*;
    vec![
        ("sample", b"\xFF\xD8\xFF\xE0\0\x10JFIF\0".to_vec(), Jpg),
        ("sample", b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR".to_vec(), Png),
        (
            "sample",
            padded(b"RIFF\x24\0\0\0WEBPVP8 ".to_vec(), 32),
            Webp,
        ),
        ("sample", ftyp(b"heic", &[b"mif1", b"heic"]), Heic),
        ("sample", tiff(None, false), Tiff),
        ("sample", ftyp(b"avif", &[b"avif", b"mif1", b"miaf"]), Avif),
        (
            "sample",
            padded(b"BM\x46\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0".to_vec(), 54),
            Bmp,
        ),
        ("sample", b"GIF89a\x01\0\x01\0\0\0\0".to_vec(), Gif),
        (
            "sample",
            b"<?xml version=\"1.0\"?>\n<!-- x -->\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>"
                .to_vec(),
            Svg,
        ),
        ("sample", tiff(Some("PENTAX"), true), Dng),
        (
            "sample",
            padded(b"II*\0\x10\0\0\0CR\x02\0".to_vec(), 32),
            Cr2,
        ),
        ("sample", ftyp(b"crx ", &[b"crx ", b"isom"]), Cr3),
        ("sample", tiff(Some("NIKON CORPORATION"), false), Nef),
        ("sample", tiff(Some("SONY"), false), Arw),
        ("sample", padded(b"FUJIFILMCCD-RAW 0201".to_vec(), 32), Raf),
        ("sample", padded(b"IIRO\x08\0\0\0".to_vec(), 32), Orf),
        ("sample", padded(b"IIU\0\x08\0\0\0".to_vec(), 32), Rw2),
        ("sample", tiff(Some("RICOH IMAGING"), false), Pef),
        ("sample", tiff(Some("SAMSUNG"), false), Srw),
        (
            "sample",
            ftyp(b"isom", &[b"isom", b"iso2", b"avc1", b"mp41"]),
            Mp4,
        ),
        ("sample", ftyp(b"qt  ", &[b"qt  "]), Mov),
        (
            "sample",
            padded(b"\x1A\x45\xDF\xA3\x42\x82\x88matroska".to_vec(), 300),
            Mkv,
        ),
        (
            "sample",
            padded(b"\x1A\x45\xDF\xA3\x42\x82\x84webm".to_vec(), 300),
            Webm,
        ),
        ("sample", riff(b"AVI "), Avi),
        ("sample", asf(true), Wmv),
        ("sample", ftyp(b"M4V ", &[b"M4V ", b"mp42"]), M4v),
        ("sample", b"FLV\x01\x05\0\0\0\x09".to_vec(), Flv),
        ("sample", padded(b"\0\0\x01\xBA\x44".to_vec(), 32), Mpeg),
        ("sample", ftyp(b"3gp4", &[b"3gp4", b"isom"]), ThreeGp),
        ("sample", b"ID3\x04\0\0\0\0\0\0\xFF\xFB".to_vec(), Mp3),
        ("sample", ftyp(b"M4A ", &[b"M4A ", b"mp42"]), M4a),
        ("sample", riff(b"WAVE"), Wav),
        ("sample", b"fLaC\0\0\0\x22".to_vec(), Flac),
        ("sample", ogg(b"\x01vorbis"), Ogg),
        ("sample", ogg(b"OpusHead"), Opus),
        (
            "sample",
            padded(b"FORM\0\0\0\x20AIFFCOMM".to_vec(), 32),
            Aiff,
        ),
        ("sample", asf(false), Wma),
        (
            "sample",
            [ftyp(b"M4A ", &[b"M4A "]), b"\0\0\0\x24alac".to_vec()].concat(),
            Alac,
        ),
        ("sample", b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n".to_vec(), Pdf),
        (
            "sample",
            zip(&[
                ("[Content_Types].xml", b"<x/>"),
                ("word/document.xml", b"<x/>"),
            ]),
            Docx,
        ),
        (
            "sample",
            zip(&[
                ("mimetype", b"application/vnd.oasis.opendocument.text"),
                ("content.xml", b"<x/>"),
            ]),
            Odt,
        ),
        ("sample", b"{\\rtf1\\ansi Hello}".to_vec(), Rtf),
        ("notes.md", b"# Title\n\nSome *text*.\n".to_vec(), Markdown),
        ("sample", b"Just some words.\n".to_vec(), Txt),
        (
            "sample",
            b"<!DOCTYPE html>\n<html><body>Hi</body></html>".to_vec(),
            Html,
        ),
        (
            "sample",
            zip(&[
                ("mimetype", b"application/epub+zip"),
                ("META-INF/container.xml", b"<x/>"),
            ]),
            Epub,
        ),
        (
            "sample",
            zip(&[
                ("Index/Document.iwa", b"\0"),
                ("Metadata/Properties.plist", b"\0"),
            ]),
            Pages,
        ),
        (
            "sample",
            zip(&[
                ("[Content_Types].xml", b"<x/>"),
                ("ppt/presentation.xml", b"<x/>"),
            ]),
            Pptx,
        ),
        ("sample", ole("/PowerPoint Document"), Ppt),
        (
            "sample",
            zip(&[(
                "mimetype",
                b"application/vnd.oasis.opendocument.presentation",
            )]),
            Odp,
        ),
        (
            "sample",
            zip(&[("Index/Document.iwa", b"\0"), ("Index/Slide-1.iwa", b"\0")]),
            Keynote,
        ),
        (
            "sample",
            zip(&[
                ("[Content_Types].xml", b"<x/>"),
                ("xl/workbook.xml", b"<x/>"),
            ]),
            Xlsx,
        ),
        ("sample", ole("/Workbook"), Xls),
        (
            "sample",
            zip(&[(
                "mimetype",
                b"application/vnd.oasis.opendocument.spreadsheet",
            )]),
            Ods,
        ),
        ("data.csv", b"name,age\nAda,36\n".to_vec(), Csv),
        ("data.tsv", b"name\tage\nAda\t36\n".to_vec(), Tsv),
        ("latin.csv", b"name;city\nZo\xEB;K\xF6ln\n".to_vec(), Csv),
        (
            "sample",
            b"1\n00:00:01,000 --> 00:00:02,000\nHello\n".to_vec(),
            Srt,
        ),
        (
            "sample",
            b"WEBVTT\n\n00:01.000 --> 00:02.000\nHello\n".to_vec(),
            Vtt,
        ),
        ("sample", b"[Script Info]\nTitle: Sample\n".to_vec(), Ass),
        ("sample", zip(&[("a.txt", b"hello")]), Zip),
        ("sample", tar("a.txt"), Tar),
        ("sample", gzip(&tar("a.txt")), TarGz),
        ("sample", gzip(b"hello"), Gz),
        ("sample", padded(b"Rar!\x1A\x07\x01\0".to_vec(), 32), Rar),
        (
            "sample",
            padded(b"7z\xBC\xAF\x27\x1C\0\x04".to_vec(), 32),
            SevenZ,
        ),
    ]
}
