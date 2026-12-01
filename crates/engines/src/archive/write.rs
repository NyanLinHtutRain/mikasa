use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, Write};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, Local};
use flate2::Compression;
use flate2::write::GzEncoder;
use mikasa_core::catalog::Format;
use mikasa_core::errors::OpError;
use tokio_util::sync::CancellationToken;
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::entries::{Entry, Kind};
use super::failed;

/// Bytes stored so far, read by the job while the archive is written.
pub(super) struct Progress {
    done: AtomicU64,
    cancel: CancellationToken,
}

impl Progress {
    pub(super) fn new(cancel: CancellationToken) -> Self {
        Self {
            done: AtomicU64::new(0),
            cancel,
        }
    }

    pub(super) fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    fn check(&self) -> io::Result<()> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        Ok(())
    }
}

/// Reads a file into the archive, counting bytes and stopping when the job is cancelled.
struct Counted<'a> {
    file: io::Take<File>,
    progress: &'a Progress,
}

impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.progress.check()?;
        let read = self.file.read(buf)?;
        self.progress.done.fetch_add(read as u64, Ordering::Relaxed);
        Ok(read)
    }
}

fn open<'a>(entry: &Entry, size: u64, progress: &'a Progress) -> io::Result<Counted<'a>> {
    let file = File::open(&entry.source)?.take(size);
    Ok(Counted { file, progress })
}

/// Writes `entries` to `output` as a ZIP, TAR or TAR.GZ archive.
pub(super) fn write(
    format: Format,
    entries: &[Entry],
    output: &Path,
    progress: &Progress,
) -> Result<(), OpError> {
    let file = BufWriter::new(File::create(output)?);
    let file = match format {
        Format::Zip => zip(file, entries, progress)?,
        Format::Tar => tar(file, entries, progress)?,
        Format::TarGz => {
            let gzip = GzEncoder::new(file, Compression::default());
            tar(gzip, entries, progress)?.finish()?
        }
        _ => return Err(OpError::Unsupported),
    };
    file.into_inner().map_err(io::IntoInnerError::into_error)?;
    Ok(())
}

fn zip<W: Write + Seek>(writer: W, entries: &[Entry], progress: &Progress) -> Result<W, OpError> {
    let mut zip = ZipWriter::new(writer);
    for entry in entries {
        progress.check()?;
        let name = zip_name(&entry.name);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(zip_time(entry));
        match &entry.kind {
            Kind::Dir => zip.add_directory(name, options).map_err(zip_error)?,
            Kind::Link(target) => zip
                .add_symlink(name, target.to_string_lossy(), options)
                .map_err(zip_error)?,
            Kind::File(size) => {
                let options = options.large_file(*size >= u64::from(u32::MAX));
                zip.start_file(name, options).map_err(zip_error)?;
                io::copy(&mut open(entry, *size, progress)?, &mut zip)?;
            }
        }
    }
    zip.finish().map_err(zip_error)
}

fn tar<W: Write>(writer: W, entries: &[Entry], progress: &Progress) -> Result<W, OpError> {
    let mut tar = tar::Builder::new(writer);
    tar.follow_symlinks(false);
    for entry in entries {
        progress.check()?;
        if let Kind::File(size) = entry.kind {
            let mut header = tar::Header::new_gnu();
            header.set_metadata(&std::fs::metadata(&entry.source)?);
            header.set_size(size);
            tar.append_data(&mut header, &entry.name, open(entry, size, progress)?)?;
        } else {
            tar.append_path_with_name(&entry.source, &entry.name)?;
        }
    }
    Ok(tar.into_inner()?)
}

/// `/`-separated, as every ZIP reader expects on every platform.
fn zip_name(name: &Path) -> String {
    let parts: Vec<_> = name
        .components()
        .filter_map(|part| match part {
            Component::Normal(part) => Some(part.to_string_lossy()),
            _ => None,
        })
        .collect();
    parts.join("/")
}

/// Local time, as ZIP readers show it; times before 1980 fall back to the format's earliest date.
fn zip_time(entry: &Entry) -> zip::DateTime {
    entry
        .modified
        .map(|time| DateTime::<Local>::from(time).naive_local())
        .and_then(|time| zip::DateTime::try_from(time).ok())
        .unwrap_or_default()
}

fn zip_error(error: ZipError) -> OpError {
    match error {
        ZipError::Io(error) => OpError::Io(error),
        error => failed(error),
    }
}
