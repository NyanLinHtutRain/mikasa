use super::Edit;
use crate::image::options::field;
use mikasa_core::operations::{OptionField, OptionKind, OptionValue, OptionValues};

const SPEED: &str = "speed";
const MIN: f64 = 0.5;
const MAX: f64 = 2.0;
const DEFAULT: f64 = 1.5;

pub(super) fn fields() -> Vec<OptionField> {
    let kind = OptionKind::Number {
        min: Some(MIN),
        max: Some(MAX),
        step: 0.05,
        unit: Some("×".into()),
    };
    vec![field(
        SPEED,
        "Speed",
        kind,
        Some(OptionValue::Number(DEFAULT)),
    )]
}

/// Plays faster or slower with the pitch kept.
pub(super) fn edit(options: &OptionValues) -> Edit {
    let speed = options.number(SPEED).unwrap_or(DEFAULT).clamp(MIN, MAX);
    Edit {
        filter: format!("atempo={speed}"),
        part: None,
        speed,
        suffix: "speed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_sets_the_tempo_within_the_range() {
        let mut options = OptionValues::default();
        assert_eq!(edit(&options).filter, "atempo=1.5");
        options.insert(SPEED, OptionValue::Number(0.75));
        assert_eq!(edit(&options).filter, "atempo=0.75");
        options.insert(SPEED, OptionValue::Number(8.0));
        assert_eq!(edit(&options).speed, MAX);
    }
}
