mod common;
#[path = "common/jobs.rs"]
mod jobs;

use mikasa_core::catalog::Format;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::OptionValues;
use mikasa_core::settings::Settings;
use mikasa_core::sidecar::{Sidecars, Tool};
use std::fs;
use std::path::{Path, PathBuf};

const SRT: &str = "1\n00:00:01,000 --> 00:00:02,500\n<i>Hello</i> there\nsecond <b>line</b>\n\n\
                   2\n00:00:03,000 --> 00:00:04,000\n{\\an8}<font color=\"#ff0000\">Red</font> & done\n\n";
const VTT: &str = "WEBVTT\n\n00:01.000 --> 00:02.500 align:start\n<i>Hello</i> there\nsecond <c.yellow>line</c>\n\n\
                   cue-2\n00:03.000 --> 00:04.000\n<c.red>Red</c> &amp; done\n\n";
const ASS: &str = "[Script Info]\nScriptType: v4.00+\nPlayResX: 384\nPlayResY: 288\n\n\
[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
Style: Default,Arial,16,&Hffffff,&Hffffff,&H0,&H0,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,0\n\n\
[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
Dialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,{\\i1}Hello{\\i0} there\\Nsecond {\\b1}line{\\b0}\n\
Dialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{\\c&H0000FF&\\pos(10,10)}Red{\\r} & done\n";

fn source(dir: &Path, from: Format) -> PathBuf {
    let (name, text) = match from {
        Format::Srt => ("subs.srt", SRT),
        Format::Vtt => ("subs.vtt", VTT),
        _ => ("subs.ass", ASS),
    };
    let path = dir.join(name);
    fs::write(&path, text).unwrap();
    path
}

async fn convert(sidecars: &Sidecars, input: &Path, to: Format) -> String {
    let operation = format!("convert.{}", to.id());
    let options = OptionValues::default();
    let job = jobs::run(
        sidecars.clone(),
        &operation,
        &[input],
        options,
        Settings::default(),
    )
    .await
    .remove(0);
    assert_eq!(job.status, JobStatus::Done, "{operation}: {:?}", job.error);
    fs::read_to_string(&job.output.unwrap().files[0]).unwrap()
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn every_pair_keeps_timings_lines_and_styling() {
    let (_bin, sidecars) = common::sidecars(&[Tool::Ffmpeg]);
    let dir = tempfile::tempdir().unwrap();
    let pairs = [
        (Format::Srt, Format::Vtt),
        (Format::Vtt, Format::Srt),
        (Format::Ass, Format::Srt),
        (Format::Ass, Format::Vtt),
    ];
    for (from, to) in pairs {
        let output = convert(&sidecars, &source(dir.path(), from), to).await;
        let (first, second) = match to {
            Format::Srt => (
                "00:00:01,000 --> 00:00:02,500",
                "00:00:03,000 --> 00:00:04,000",
            ),
            _ => ("00:01.000 --> 00:02.500", "00:03.000 --> 00:04.000"),
        };
        let context = format!("{from:?} to {to:?}:\n{output}");
        assert_eq!(to == Format::Vtt, output.starts_with("WEBVTT"), "{context}");
        assert!(
            output.contains(first) && output.contains(second),
            "{context}"
        );
        assert!(output.contains("<i>Hello</i> there\nsecond "), "{context}");
        assert!(output.contains("Red"), "{context}");
        if from == Format::Ass && to == Format::Srt {
            assert!(output.contains("second <b>line</b>"), "{context}");
            assert!(
                output.contains("<font color=\"#ff0000\">Red</font>"),
                "{context}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn txt_has_only_the_dialogue() {
    let (_bin, sidecars) = common::sidecars(&[Tool::Ffmpeg]);
    let dir = tempfile::tempdir().unwrap();
    for from in [Format::Srt, Format::Vtt, Format::Ass] {
        let text = convert(&sidecars, &source(dir.path(), from), Format::Txt).await;
        assert_eq!(text, "Hello there\nsecond line\nRed & done\n", "{from:?}");
    }
}
