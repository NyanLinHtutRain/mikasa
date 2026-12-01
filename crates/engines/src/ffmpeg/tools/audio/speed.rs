use super::Edit;
use crate::ffmpeg::tools::speed::{self, AUDIO};
use mikasa_core::operations::{OptionField, OptionValues};

pub(super) fn fields() -> Vec<OptionField> {
    vec![speed::field_for(AUDIO)]
}

/// Plays faster or slower with the pitch kept.
pub(super) fn edit(options: &OptionValues) -> Edit {
    let speed = speed::read(options, AUDIO);
    Edit {
        filter: speed::tempo(speed),
        part: None,
        speed,
        suffix: "speed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mikasa_core::operations::OptionValue;

    #[test]
    fn speed_sets_the_tempo_within_the_range() {
        let mut options = OptionValues::default();
        assert_eq!(edit(&options).filter, "atempo=1.5");
        options.insert("speed", OptionValue::Number(0.75));
        assert_eq!(edit(&options).filter, "atempo=0.75");
        options.insert("speed", OptionValue::Number(8.0));
        assert_eq!(edit(&options).speed, AUDIO.max);
    }
}
