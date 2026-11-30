//! The Mode, Preset and Target size options every family's Compress tool shares (COMP).
use crate::image::options::{field, select, shown_when};
use mikasa_core::operations::{OptionField, OptionKind, OptionValue, OptionValues};

const MODE: &str = "compressMode";
const PRESET: &str = "preset";
const TARGET: &str = "target";
const TARGET_SIZE: &str = "targetSize";
const PRESETS: [(&str, &str); 3] = [
    ("small", "Small"),
    ("balanced", "Balanced"),
    ("high", "High quality"),
];
const MEGABYTE: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Preset {
    Small,
    Balanced,
    High,
}

/// What the user asked a Compress job for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Goal {
    Preset(Preset),
    /// The largest output size in bytes.
    Target(u64),
}

pub(crate) fn fields() -> Vec<OptionField> {
    let modes = [(PRESET, "Preset"), (TARGET, "Target size")];
    let target = field(
        TARGET_SIZE,
        "Target size",
        OptionKind::FileSize,
        Some(OptionValue::Bytes(MEGABYTE)),
    );
    vec![
        select(MODE, "Mode", &modes, PRESET),
        shown_when(select(PRESET, "Preset", &PRESETS, "balanced"), MODE, PRESET),
        shown_when(target, MODE, TARGET),
    ]
}

pub(crate) fn goal(options: &OptionValues) -> Goal {
    if options.text(MODE) == Some(TARGET) {
        return Goal::Target(options.bytes(TARGET_SIZE).unwrap_or(MEGABYTE));
    }
    Goal::Preset(match options.text(PRESET) {
        Some("small") => Preset::Small,
        Some("high") => Preset::High,
        _ => Preset::Balanced,
    })
}

pub(crate) fn not_smaller(name: &str) -> String {
    format!("{name} did not get smaller with this preset. Try Small or a target size.")
}
pub(crate) fn above_target(name: &str, size: u64, target: u64) -> String {
    format!(
        "The smallest {name} could get is {}, above the {} target. Try a larger target.",
        size_label(size),
        size_label(target)
    )
}
/// A size the way the UI's size field shows it, in 1024-byte kilobytes.
pub(crate) fn size_label(bytes: u64) -> String {
    let kilobytes = bytes as f64 / 1024.0;
    if kilobytes < 1024.0 {
        format!("{} KB", kilobytes.ceil())
    } else {
        format!("{:.1} MB", kilobytes / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_like_the_size_field() {
        assert_eq!(size_label(51_200), "50 KB");
        assert_eq!(size_label(51_201), "51 KB");
        assert_eq!(size_label(3 * 1024 * 1024 / 2), "1.5 MB");
    }

    #[test]
    fn goal_follows_the_mode() {
        let mut options = OptionValues::default();
        assert_eq!(goal(&options), Goal::Preset(Preset::Balanced));
        options.insert(PRESET, OptionValue::Text("small".into()));
        assert_eq!(goal(&options), Goal::Preset(Preset::Small));
        options.insert(MODE, OptionValue::Text(TARGET.into()));
        assert_eq!(goal(&options), Goal::Target(MEGABYTE));
        options.insert(TARGET_SIZE, OptionValue::Bytes(5000));
        assert_eq!(goal(&options), Goal::Target(5000));
    }
}
