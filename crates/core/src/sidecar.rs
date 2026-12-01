use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::errors::OpError;
use crate::operations::{EngineAvailability, EngineId};

#[cfg(test)]
mod tests;

const STDERR_TAIL: usize = 4096;
const OSASCRIPT: &str = "/usr/bin/osascript";

/// A bundled command-line tool; keep in the order of `scripts/sidecars.json` and `externalBin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Ffmpeg,
    Ffprobe,
    Mutool,
    Gs,
    Pandoc,
}

impl Tool {
    pub const ALL: [Tool; 5] = [
        Tool::Ffmpeg,
        Tool::Ffprobe,
        Tool::Mutool,
        Tool::Gs,
        Tool::Pandoc,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Ffmpeg => "ffmpeg",
            Tool::Ffprobe => "ffprobe",
            Tool::Mutool => "mutool",
            Tool::Gs => "gs",
            Tool::Pandoc => "pandoc",
        }
    }

    pub fn file_name(self) -> String {
        format!("{}{}", self.name(), std::env::consts::EXE_SUFFIX)
    }

    pub fn engine(self) -> EngineId {
        match self {
            Tool::Ffmpeg | Tool::Ffprobe => EngineId::Ffmpeg,
            Tool::Mutool => EngineId::Mupdf,
            Tool::Gs => EngineId::Ghostscript,
            Tool::Pandoc => EngineId::Pandoc,
        }
    }
}

/// Finds and runs the bundled tools in one folder, and the user's LibreOffice and Apple Pages.
#[derive(Debug, Clone)]
pub struct Sidecars {
    bin_dir: PathBuf,
    soffice: Option<PathBuf>,
    pages: bool,
}

impl Sidecars {
    pub fn new(bin_dir: PathBuf) -> Self {
        Self {
            bin_dir,
            soffice: None,
            pages: false,
        }
    }

    /// Sets the installed LibreOffice `soffice`, found once at startup.
    pub fn with_soffice(mut self, soffice: Option<PathBuf>) -> Self {
        self.soffice = soffice;
        self
    }
    /// Records whether Apple Pages is installed, found once at startup.
    pub fn with_pages(mut self, installed: bool) -> Self {
        self.pages = installed;
        self
    }

    pub fn path(&self, tool: Tool) -> PathBuf {
        self.bin_dir.join(tool.file_name())
    }

    /// Empty stub files from `npm run sidecars -- --stub` count as missing.
    pub fn is_available(&self, tool: Tool) -> bool {
        fs::metadata(self.path(tool)).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
    }

    /// An engine is available only when all of its tools are.
    pub fn availability(&self) -> EngineAvailability {
        let mut engines = EngineAvailability::default();
        for tool in Tool::ALL {
            let engine = tool.engine();
            let available = Tool::ALL
                .into_iter()
                .filter(|other| other.engine() == engine)
                .all(|other| self.is_available(other));
            engines.set(engine, available);
        }
        engines.set(EngineId::LibreOffice, self.soffice.is_some());
        engines.set(EngineId::Pages, self.pages);
        engines
    }

    /// Runs `tool` and passes each stdout line to `on_line`; cancelling kills it.
    pub async fn run(
        &self,
        tool: Tool,
        args: &[OsString],
        cancel: &CancellationToken,
        on_line: Option<&mut (dyn FnMut(&str) + Send)>,
    ) -> Result<(), OpError> {
        self.run_for_log(tool, args, cancel, on_line)
            .await
            .map(drop)
    }

    /// Like `run`, returning the last 4 KB of stderr, where some tools print what they measured.
    pub async fn run_for_log(
        &self,
        tool: Tool,
        args: &[OsString],
        cancel: &CancellationToken,
        on_line: Option<&mut (dyn FnMut(&str) + Send)>,
    ) -> Result<String, OpError> {
        if !self.is_available(tool) {
            return Err(OpError::EngineMissing(tool.engine()));
        }
        run_program(tool.name(), &self.path(tool), args, cancel, on_line).await
    }

    /// Runs the installed LibreOffice `soffice`; cancelling kills it.
    pub async fn run_soffice(
        &self,
        args: &[OsString],
        cancel: &CancellationToken,
    ) -> Result<(), OpError> {
        let Some(soffice) = &self.soffice else {
            return Err(OpError::EngineMissing(EngineId::LibreOffice));
        };
        run_program(EngineId::LibreOffice.label(), soffice, args, cancel, None)
            .await
            .map(drop)
    }
    /// Runs macOS `osascript` with `args` to drive the installed Apple Pages; cancelling kills it.
    pub async fn run_pages(
        &self,
        args: &[OsString],
        cancel: &CancellationToken,
    ) -> Result<(), OpError> {
        if !self.pages {
            return Err(OpError::EngineMissing(EngineId::Pages));
        }
        let program = Path::new(OSASCRIPT);
        run_program(EngineId::Pages.label(), program, args, cancel, None)
            .await
            .map(drop)
    }
}

async fn run_program(
    name: &str,
    program: &Path,
    args: &[OsString],
    cancel: &CancellationToken,
    on_line: Option<&mut (dyn FnMut(&str) + Send)>,
) -> Result<String, OpError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let finished = async {
        let (lines, tail, status) =
            tokio::join!(read_lines(stdout, on_line), read_tail(stderr), child.wait());
        lines?;
        Ok::<_, std::io::Error>((status?, tail?))
    };
    let outcome = tokio::select! {
        biased;
        () = cancel.cancelled() => None,
        outcome = finished => Some(outcome),
    };
    let Some(outcome) = outcome else {
        child.kill().await?;
        return Err(OpError::Cancelled);
    };
    let (status, tail) = outcome?;
    let tail = String::from_utf8_lossy(&tail).into_owned();
    if status.success() {
        Ok(tail)
    } else {
        Err(OpError::EngineFailed {
            engine: name.to_string(),
            details: tail,
        })
    }
}

async fn read_lines(
    stream: Option<impl AsyncRead + Unpin>,
    mut on_line: Option<&mut (dyn FnMut(&str) + Send)>,
) -> std::io::Result<()> {
    let Some(stream) = stream else {
        return Ok(());
    };
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line).await? > 0 {
        if let Some(on_line) = on_line.as_deref_mut() {
            on_line(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']));
        }
        line.clear();
    }
    Ok(())
}

async fn read_tail(stream: Option<impl AsyncRead + Unpin>) -> std::io::Result<Vec<u8>> {
    let mut tail = Vec::new();
    let Some(mut stream) = stream else {
        return Ok(tail);
    };
    let mut chunk = [0; 1024];
    loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(tail);
        }
        tail.extend_from_slice(&chunk[..read]);
        let excess = tail.len().saturating_sub(STDERR_TAIL);
        tail.drain(..excess);
    }
}
