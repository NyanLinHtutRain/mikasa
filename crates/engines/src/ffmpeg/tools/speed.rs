//! The speed option and tempo filter shared by the video and audio speed tools.
use crate::image::options::field;
use mikasa_core::operations::{OptionField, OptionKind, OptionValue, OptionValues};

const SPEED: &str = "speed";
const DEFAULT: f64 = 1.5;
/// The slowest tempo one atempo filter takes.
const SLOWEST_STEP: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Limits {
    pub min: f64,
    pub max: f64,
}

pub(super) const AUDIO: Limits = Limits { min: 0.5, max: 2.0 };
pub(super) const VIDEO: Limits = Limits {
    min: 0.25,
    max: 4.0,
};

pub(super) fn field_for(limits: Limits) -> OptionField {
    let kind = OptionKind::Number {
        min: Some(limits.min),
        max: Some(limits.max),
        step: 0.05,
        unit: Some("×".into()),
    };
    field(SPEED, "Speed", kind, Some(OptionValue::Number(DEFAULT)))
}

pub(super) fn read(options: &OptionValues, limits: Limits) -> f64 {
    options
        .number(SPEED)
        .unwrap_or(DEFAULT)
        .clamp(limits.min, limits.max)
}

/// An audio filter that plays `speed` times faster with the pitch kept.
pub(super) fn tempo(speed: f64) -> String {
    let mut steps = Vec::new();
    let mut left = speed;
    while left < SLOWEST_STEP {
        steps.push(format!("atempo={SLOWEST_STEP}"));
        left /= SLOWEST_STEP;
    }
    steps.push(format!("atempo={left}"));
    steps.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_below_half_chain_tempo_steps() {
        assert_eq!(tempo(1.5), "atempo=1.5");
        assert_eq!(tempo(4.0), "atempo=4");
        assert_eq!(tempo(0.25), "atempo=0.5,atempo=0.5");
    }

    #[test]
    fn speed_stays_within_the_limits() {
        let mut options = OptionValues::default();
        assert_eq!(read(&options, VIDEO), DEFAULT);
        options.insert(SPEED, OptionValue::Number(0.1));
        assert_eq!(read(&options, VIDEO), VIDEO.min);
        assert_eq!(read(&options, AUDIO), AUDIO.min);
    }
}
