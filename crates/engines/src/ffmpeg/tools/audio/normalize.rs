use super::Edit;
use crate::ffmpeg::convert::map;
use crate::ffmpeg::probe::MediaInfo;
use crate::ffmpeg::{os_args, run_for_log};
use crate::image::options::select;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{OptionField, OptionValues};
use mikasa_core::sidecar::Tool;
use serde::Deserialize;
use std::path::Path;

const TARGET: &str = "target";
const TRUE_PEAK: f64 = -1.5;
/// A wide loudness range keeps loudnorm in linear mode, so the dynamics stay as they are.
const RANGE: f64 = 20.0;
const DEFAULT_RATE: u32 = 48_000;

pub(super) fn fields() -> Vec<OptionField> {
    let targets = [
        ("podcast", "Podcast (−16 LUFS)"),
        ("music", "Music (−14 LUFS)"),
        ("broadcast", "Broadcast (−23 LUFS)"),
    ];
    vec![select(TARGET, "Target", &targets, "podcast")]
}

fn target(options: &OptionValues) -> f64 {
    match options.text(TARGET) {
        Some("music") => -14.0,
        Some("broadcast") => -23.0,
        _ => -16.0,
    }
}

/// Measures the loudness in a first pass and returns the second pass, which applies it.
pub(super) async fn edit(
    ctx: &JobContext,
    input: &Path,
    info: &MediaInfo,
    options: &OptionValues,
    report: impl FnMut(f32) + Send,
) -> Result<Edit, OpError> {
    let audio = info.audio().ok_or(OpError::Unsupported)?;
    let loudnorm = format!("loudnorm=I={}:TP={TRUE_PEAK}:LRA={RANGE}", target(options));
    let mut args = os_args(&["-i"]);
    args.push(input.into());
    args.extend(map(audio));
    let measure = format!("{loudnorm}:print_format=json");
    args.extend(os_args(&["-af", &measure, "-f", "null", "-"]));
    let log = run_for_log(
        ctx.sidecars(),
        &args,
        info.duration,
        ctx.cancel_token(),
        report,
    )
    .await?;
    // loudnorm works at 192 kHz; the output goes back to the file's own rate.
    let rate = audio.sample_rate.unwrap_or(DEFAULT_RATE);
    Ok(Edit {
        filter: format!(
            "{loudnorm}:{}:linear=true,aresample={rate}",
            measured(&log)?
        ),
        part: None,
        speed: 1.0,
        suffix: "normalized",
    })
}

#[derive(Deserialize)]
struct Measured {
    input_i: String,
    input_tp: String,
    input_lra: String,
    input_thresh: String,
    target_offset: String,
}

/// The loudnorm options for what the first pass printed at the end of `log`.
fn measured(log: &str) -> Result<String, OpError> {
    let json = log
        .rfind('{')
        .and_then(|start| Some(&log[start..=start + log[start..].find('}')?]));
    let measured: Measured = json
        .and_then(|json| serde_json::from_str(json).ok())
        .ok_or_else(|| OpError::EngineFailed {
            engine: Tool::Ffmpeg.name().into(),
            details: format!("loudnorm printed no measurements: {log}"),
        })?;
    let values = [
        &measured.input_i,
        &measured.input_tp,
        &measured.input_lra,
        &measured.input_thresh,
        &measured.target_offset,
    ];
    let finite = values
        .iter()
        .all(|value| value.parse::<f64>().is_ok_and(f64::is_finite));
    if !finite {
        return Err(OpError::InvalidOptions(
            "This file is silent, so there is nothing to normalize.".into(),
        ));
    }
    let [i, tp, lra, thresh, offset] = values;
    Ok(format!(
        "measured_I={i}:measured_TP={tp}:measured_LRA={lra}:measured_thresh={thresh}:offset={offset}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mikasa_core::operations::OptionValue;

    fn log(input_i: &str) -> String {
        format!(
            "[Parsed_loudnorm_0 @ 0x1]\n{{\n\t\"input_i\" : \"{input_i}\",\n\t\"input_tp\" : \"-41.51\",\n\t\"input_lra\" : \"0.00\",\n\t\"input_thresh\" : \"-52.25\",\n\t\"output_i\" : \"-15.95\",\n\t\"normalization_type\" : \"dynamic\",\n\t\"target_offset\" : \"-0.05\"\n}}\n[out#0/null @ 0x2] video:0KiB audio:3750KiB\n"
        )
    }

    #[test]
    fn measurements_become_the_second_pass_options() {
        assert_eq!(
            measured(&log("-42.25")).unwrap(),
            "measured_I=-42.25:measured_TP=-41.51:measured_LRA=0.00:measured_thresh=-52.25:offset=-0.05"
        );
    }

    #[test]
    fn silence_and_a_missing_report_fail() {
        assert!(matches!(
            measured(&log("-inf")),
            Err(OpError::InvalidOptions(_))
        ));
        assert!(matches!(
            measured("no report"),
            Err(OpError::EngineFailed { .. })
        ));
    }

    #[test]
    fn targets_follow_the_option() {
        let mut options = OptionValues::default();
        assert_eq!(target(&options), -16.0);
        options.insert(TARGET, OptionValue::Text("broadcast".into()));
        assert_eq!(target(&options), -23.0);
    }
}
