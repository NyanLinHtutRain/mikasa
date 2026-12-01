//! Reads an archive with libarchive into a folder, one entry at a time.
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use compress_tools::{ArchiveContents, ArchiveIteratorBuilder, ArchivePassword};
use mikasa_core::errors::OpError;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use super::failed;

const KIND: u32 = 0o170000;
const DIRECTORY: u32 = 0o040000;
const REGULAR: u32 = 0o100000;

/// State shared between the job and the thread that unpacks.
pub(super) struct Shared {
    cancel: CancellationToken,
    /// Output size that pauses the job to ask whether to go on.
    limit: u64,
    confirmed: AtomicBool,
    asks: mpsc::UnboundedSender<oneshot::Sender<bool>>,
    /// How far into the archive file libarchive has read.
    read: AtomicU64,
}

impl Shared {
    pub(super) fn new(
        cancel: CancellationToken,
        limit: u64,
        asks: mpsc::UnboundedSender<oneshot::Sender<bool>>,
    ) -> Self {
        Self {
            cancel,
            limit,
            confirmed: AtomicBool::new(false),
            asks,
            read: AtomicU64::new(0),
        }
    }

    pub(super) fn read(&self) -> u64 {
        self.read.load(Ordering::Relaxed)
    }

    fn may_grow_to(&self, written: u64) -> Result<(), OpError> {
        if written <= self.limit || self.confirmed.load(Ordering::Relaxed) {
            return Ok(());
        }
        let (answer, reply) = oneshot::channel();
        self.asks.send(answer).map_err(|_| OpError::Cancelled)?;
        if !reply.blocking_recv().unwrap_or(false) {
            return Err(OpError::Cancelled);
        }
        self.confirmed.store(true, Ordering::Relaxed);
        Ok(())
    }
}

#[derive(Clone)]
pub(super) struct Request {
    pub archive: PathBuf,
    pub folder: PathBuf,
    pub password: Option<String>,
    /// Name for the one file in a GZ, whose stream carries none.
    pub single: Option<OsString>,
}

pub(super) fn unpack(request: &Request, shared: &Arc<Shared>) -> Result<(), OpError> {
    let source = Counted {
        file: File::open(&request.archive)?,
        position: 0,
        shared: shared.clone(),
    };
    let mut builder = ArchiveIteratorBuilder::new(source)
        .decoder(lossy)
        .raw_format(request.single.is_some())
        .mtree_format(false);
    if let Some(password) = &request.password {
        let password = ArchivePassword::new(password).map_err(|_| OpError::WrongPassword)?;
        builder = builder.with_password(password);
    }
    let entries = builder.build().map_err(read_error)?;
    let mut current: Option<File> = None;
    let mut written = 0u64;
    for content in entries {
        if shared.cancel.is_cancelled() {
            return Err(OpError::Cancelled);
        }
        match content {
            ArchiveContents::StartOfEntry(name, stat) => {
                current = None;
                let path = match &request.single {
                    Some(single) => Some(PathBuf::from(single)),
                    None => safe_path(&name)?,
                };
                if let Some(path) = path {
                    current = create(&request.folder.join(path), kind(stat.st_mode))?;
                }
            }
            ArchiveContents::DataChunk(data) => {
                if let Some(file) = &mut current {
                    written += data.len() as u64;
                    shared.may_grow_to(written)?;
                    file.write_all(&data)?;
                }
            }
            ArchiveContents::EndOfEntry => current = None,
            ArchiveContents::Err(error) => return Err(read_error(error)),
        }
    }
    Ok(())
}

/// Makes a folder or an empty file for an entry; links and special files are skipped.
fn create(path: &Path, kind: u32) -> Result<Option<File>, OpError> {
    match kind {
        DIRECTORY => fs::create_dir_all(path)?,
        REGULAR => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            return Ok(Some(File::create(path)?));
        }
        _ => {}
    }
    Ok(None)
}

fn kind(mode: impl Into<u32>) -> u32 {
    mode.into() & KIND
}

/// The entry's path inside the output folder, `None` for the folder itself.
fn safe_path(name: &str) -> Result<Option<PathBuf>, OpError> {
    let unsafe_path = || {
        OpError::InvalidOptions(format!(
            "The archive has a file that would be saved outside its folder ({name}). Mikasa stopped so nothing is written there."
        ))
    };
    if name.starts_with(['/', '\\']) {
        return Err(unsafe_path());
    }
    let mut path = PathBuf::new();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return Err(unsafe_path()),
            _ => {}
        }
        let mut components = Path::new(part).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(part)), None) => path.push(part),
            _ => return Err(unsafe_path()),
        }
    }
    Ok((!path.as_os_str().is_empty()).then_some(path))
}

fn lossy(name: &[u8]) -> compress_tools::Result<String> {
    Ok(String::from_utf8_lossy(name).into_owned())
}

fn read_error(error: compress_tools::Error) -> OpError {
    let details = error.to_string();
    if details.contains("Passphrase required") {
        OpError::PasswordRequired
    } else if details.contains("Incorrect passphrase") {
        OpError::WrongPassword
    } else if details.to_ascii_lowercase().contains("encrypt") {
        OpError::InvalidOptions(
            "This archive is protected by a password in a way Mikasa cannot open. Only password-protected ZIP files are supported.".into(),
        )
    } else if let compress_tools::Error::Io(error) = error {
        OpError::Io(error)
    } else {
        failed(details)
    }
}

/// The archive file, recording how far it has been read for progress.
struct Counted {
    file: File,
    position: u64,
    shared: Arc<Shared>,
}

impl Counted {
    fn at(&mut self, position: u64) {
        self.position = position;
        self.shared.read.fetch_max(position, Ordering::Relaxed);
    }
}

impl Read for Counted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.file.read(buf)?;
        self.at(self.position + read as u64);
        Ok(read)
    }
}

impl Seek for Counted {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let position = self.file.seek(to)?;
        self.at(position);
        Ok(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> Option<String> {
        safe_path(name)
            .unwrap()
            .map(|path| path.to_string_lossy().replace('\\', "/"))
    }

    #[test]
    fn plain_and_dotted_paths_stay_inside() {
        assert_eq!(path("a/b.txt").as_deref(), Some("a/b.txt"));
        assert_eq!(path("./a//b/").as_deref(), Some("a/b"));
        assert_eq!(path("dir\\file.txt").as_deref(), Some("dir/file.txt"));
        assert_eq!(path("..name/x..").as_deref(), Some("..name/x.."));
        assert_eq!(path("./"), None);
    }

    #[test]
    fn traversal_and_absolute_paths_are_rejected() {
        for name in [
            "../evil.txt",
            "a/../../evil.txt",
            "a\\..\\evil.txt",
            "/etc/passwd",
            "\\server\\share",
        ] {
            assert!(
                matches!(safe_path(name), Err(OpError::InvalidOptions(_))),
                "{name}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn drive_paths_are_rejected_on_windows() {
        assert!(safe_path("C:/Windows/evil.dll").is_err());
        assert!(safe_path("C:evil.dll").is_err());
    }
}
