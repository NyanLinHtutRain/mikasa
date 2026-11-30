use std::fs::{self, File};
use std::io::Write;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;

use crate::operations::{OptionField, OptionValue};
use crate::output::OutputLocation;

#[cfg(test)]
mod tests;

const FILE_NAME: &str = "settings.json";
const TEMP_FILE_NAME: &str = "settings.json.tmp";
/// The option whose default is `Settings::image_quality`.
pub const IMAGE_QUALITY_OPTION: &str = "imageQuality";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum CleanStyle {
    RichText,
    PlainText,
    Markdown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub output_location: OutputLocation,
    pub keep_metadata: bool,
    pub image_quality: u8,
    /// `None` means automatic: half the CPU cores, at least one.
    pub concurrency: Option<u32>,
    pub clean_style: CleanStyle,
    /// `None` means the system default font.
    pub clean_font: Option<String>,
    /// `None` lets the target app decide.
    pub clean_font_size: Option<f32>,
    /// A Tauri accelerator; `None` disables the hotkey.
    pub clean_hotkey: Option<String>,
    pub launch_at_login: bool,
    pub update_check: bool,
    /// The LibreOffice `soffice` to use; `None` finds it automatically. Read at startup.
    pub libre_office_path: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            output_location: OutputLocation::NextToOriginal,
            keep_metadata: true,
            image_quality: 85,
            concurrency: None,
            clean_style: CleanStyle::RichText,
            clean_font: None,
            clean_font_size: None,
            clean_hotkey: Some("CommandOrControl+Shift+V".into()),
            launch_at_login: false,
            update_check: false,
            libre_office_path: None,
        }
    }
}

impl Settings {
    /// Reads `settings.json` from `dir`; anything missing or invalid falls back to its default.
    pub fn load(dir: &Path) -> Settings {
        let Ok(text) = fs::read_to_string(dir.join(FILE_NAME)) else {
            return Settings::default();
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(stored)) => Self::merge(stored),
            _ => Settings::default(),
        }
    }

    /// Writes `settings.json` in `dir` through a temp file so a crash never leaves it half written.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        let temp = dir.join(TEMP_FILE_NAME);
        let mut file = File::create(&temp)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, dir.join(FILE_NAME))
    }

    /// Fills in the defaults of options that follow a setting.
    pub fn apply_option_defaults(&self, fields: &mut [OptionField]) {
        for field in fields.iter_mut() {
            if field.key == IMAGE_QUALITY_OPTION {
                field.default = Some(OptionValue::Number(f64::from(self.image_quality)));
            }
        }
    }
    pub fn job_concurrency(&self) -> usize {
        match self.concurrency {
            Some(count) => count.max(1) as usize,
            None => (std::thread::available_parallelism().map_or(1, NonZeroUsize::get) / 2).max(1),
        }
    }

    fn merge(stored: Map<String, Value>) -> Settings {
        let Ok(Value::Object(mut merged)) = serde_json::to_value(Settings::default()) else {
            return Settings::default();
        };
        for (key, value) in stored {
            let Some(slot) = merged.get_mut(&key) else {
                continue;
            };
            let previous = std::mem::replace(slot, value);
            if Self::parse(&merged).is_none() {
                merged.insert(key, previous);
            }
        }
        Self::parse(&merged).unwrap_or_default()
    }

    fn parse(map: &Map<String, Value>) -> Option<Settings> {
        serde_json::from_value::<Settings>(Value::Object(map.clone()))
            .ok()
            .filter(Settings::is_valid)
    }

    pub fn is_valid(&self) -> bool {
        (1..=100).contains(&self.image_quality)
            && self.concurrency.is_none_or(|count| count >= 1)
            && self
                .clean_font_size
                .is_none_or(|size| size.is_finite() && size > 0.0)
    }
}
