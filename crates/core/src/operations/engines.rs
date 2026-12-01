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
    Pages,
}

impl EngineId {
    pub const ALL: [EngineId; 6] = [
        EngineId::Ffmpeg,
        EngineId::Mupdf,
        EngineId::Ghostscript,
        EngineId::Pandoc,
        EngineId::LibreOffice,
        EngineId::Pages,
    ];
    pub fn label(self) -> &'static str {
        match self {
            EngineId::Ffmpeg => "FFmpeg",
            EngineId::Mupdf => "MuPDF",
            EngineId::Ghostscript => "Ghostscript",
            EngineId::Pandoc => "pandoc",
            EngineId::LibreOffice => "LibreOffice",
            EngineId::Pages => "Apple Pages",
        }
    }

    /// True for engines the user installs; Mikasa bundles all others.
    pub fn user_installed(self) -> bool {
        matches!(self, EngineId::LibreOffice | EngineId::Pages)
    }
    /// True when operations needing this engine are hidden while it is missing, instead of
    /// shown with an install note. Pages output exists only where Pages is installed (PLAT-4).
    pub fn hidden_when_missing(self) -> bool {
        !self.user_installed() || self == EngineId::Pages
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
