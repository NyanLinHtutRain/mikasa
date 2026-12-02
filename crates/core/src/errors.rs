use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::operations::EngineId;

/// Every failure an operation can report; `Display` is the user message.
#[derive(Debug, thiserror::Error)]
pub enum OpError {
    #[error("This file type is not supported for this operation.")]
    Unsupported,
    #[error("{0}")]
    InvalidOptions(String),
    #[error("{}", engine_missing_message(*.0))]
    EngineMissing(EngineId),
    #[error("The conversion failed. Open Details to see what went wrong.")]
    EngineFailed { engine: String, details: String },
    #[error("This file is protected by a password. Enter the password to continue.")]
    PasswordRequired,
    #[error("The password is not correct. Check it and try again.")]
    WrongPassword,
    #[error("The job was cancelled.")]
    Cancelled,
    #[error("Mikasa cannot save files in this folder. Choose another folder.")]
    FolderNotWritable { folder: PathBuf },
    #[error(
        "A file could not be read or saved. Check that it exists and that you have permission."
    )]
    Io(#[from] std::io::Error),
}

fn engine_missing_message(engine: EngineId) -> String {
    let label = engine.label();
    if engine.user_installed() {
        format!("This needs {label}, which is not installed. Install {label} and try again.")
    } else {
        format!(
            "This needs {label}, which is missing from this copy of Mikasa. Reinstall Mikasa and try again."
        )
    }
}

impl OpError {
    pub fn message(&self) -> String {
        self.to_string()
    }

    /// Stable identifier the UI can match on.
    pub fn code(&self) -> &'static str {
        match self {
            OpError::Unsupported => "unsupported",
            OpError::InvalidOptions(_) => "invalidOptions",
            OpError::EngineMissing(_) => "engineMissing",
            OpError::EngineFailed { .. } => "engineFailed",
            OpError::PasswordRequired => "passwordRequired",
            OpError::WrongPassword => "wrongPassword",
            OpError::Cancelled => "cancelled",
            OpError::FolderNotWritable { .. } => "folderNotWritable",
            OpError::Io(_) => "io",
        }
    }

    /// Technical text for the Details section and the log.
    pub fn details(&self) -> Option<String> {
        match self {
            OpError::EngineFailed { engine, details } => Some(format!("{engine}: {details}")),
            OpError::FolderNotWritable { folder } => Some(folder.display().to_string()),
            OpError::Io(error) => Some(error.to_string()),
            _ => None,
        }
    }
}

/// The error shape the UI receives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ErrorInfo {
    pub code: String,
    pub message: String,
    pub details: Option<String>,
}

impl From<&OpError> for ErrorInfo {
    fn from(error: &OpError) -> Self {
        Self {
            code: error.code().to_string(),
            message: error.message(),
            details: error.details(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn all_variants() -> Vec<OpError> {
        vec![
            OpError::Unsupported,
            OpError::InvalidOptions("Quality must be between 1 and 100.".into()),
            OpError::EngineMissing(EngineId::LibreOffice),
            OpError::EngineFailed {
                engine: "ffmpeg".into(),
                details: "exit code 1".into(),
            },
            OpError::PasswordRequired,
            OpError::WrongPassword,
            OpError::Cancelled,
            OpError::FolderNotWritable {
                folder: PathBuf::from("/locked"),
            },
            OpError::Io(std::io::Error::other("disk full")),
        ]
    }

    #[test]
    fn every_variant_has_a_sentence_message() {
        for error in all_variants() {
            let message = error.message();
            assert!(message.ends_with('.'), "{error:?}: {message}");
            assert!(message.chars().next().is_some_and(char::is_uppercase));
        }
    }

    #[test]
    fn codes_are_unique() {
        let codes: HashSet<_> = all_variants().iter().map(OpError::code).collect();
        assert_eq!(codes.len(), all_variants().len());
    }

    #[test]
    fn engine_missing_names_the_engine() {
        let message = OpError::EngineMissing(EngineId::LibreOffice).message();
        assert_eq!(
            message,
            "This needs LibreOffice, which is not installed. Install LibreOffice and try again."
        );
        assert!(
            OpError::EngineMissing(EngineId::Ffmpeg)
                .message()
                .contains("Reinstall Mikasa")
        );
    }

    #[test]
    fn missing_pandoc_is_a_plain_sentence_with_a_fix() {
        let message = OpError::EngineMissing(EngineId::Pandoc).message();
        assert!(message.contains("pandoc") && message.contains("Reinstall Mikasa"));
    }

    #[test]
    fn error_info_carries_details() {
        let info = ErrorInfo::from(&OpError::Io(std::io::Error::other("disk full")));
        assert_eq!(info.code, "io");
        assert_eq!(info.details.as_deref(), Some("disk full"));
        assert_eq!(ErrorInfo::from(&OpError::Cancelled).details, None);
    }
}
