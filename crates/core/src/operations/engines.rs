use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use specta::Type;

/// External programs an operation can need; crate engines are always present.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum EngineId {
    Ffmpeg,
    Mupdf,
    Ghostscript,
    Pandoc,
    LibreOffice,
}

impl EngineId {
    pub const ALL: [EngineId; 5] = [
        EngineId::Ffmpeg,
        EngineId::Mupdf,
        EngineId::Ghostscript,
        EngineId::Pandoc,
        EngineId::LibreOffice,
    ];
    pub fn label(self) -> &'static str {
        match self {
            EngineId::Ffmpeg => "FFmpeg",
            EngineId::Mupdf => "MuPDF",
            EngineId::Ghostscript => "Ghostscript",
            EngineId::Pandoc => "pandoc",
            EngineId::LibreOffice => "LibreOffice",
        }
    }

    /// True for engines the user installs; Mikasa bundles all others.
    pub fn user_installed(self) -> bool {
        matches!(self, EngineId::LibreOffice)
    }

    /// Where the user gets an engine Mikasa does not bundle.
    pub fn install_url(self) -> Option<&'static str> {
        match self {
            EngineId::LibreOffice => Some("https://www.libreoffice.org/download/"),
            _ => None,
        }
    }
}

/// Which engines were found at startup; missing entries count as unavailable.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct EngineAvailability(BTreeMap<EngineId, bool>);

impl EngineAvailability {
    pub fn set(&mut self, engine: EngineId, available: bool) {
        self.0.insert(engine, available);
    }

    pub fn is_available(&self, engine: EngineId) -> bool {
        self.0.get(&engine).copied().unwrap_or(false)
    }
}
