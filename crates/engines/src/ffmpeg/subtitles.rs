use super::os_args;
use async_trait::async_trait;
use mikasa_core::catalog::{ConversionRow, ConversionTable, ConvertEngine, Format, Step};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::OptionValues;
use std::path::Path;
use std::sync::Arc;

const INPUTS: [Format; 3] = [Format::Srt, Format::Vtt, Format::Ass];

/// Adds the CONV-SUB rows; TXT goes through SRT first so every input loses its markup the same way.
pub(super) fn add_conversions(table: &mut ConversionTable) {
    let engine: Arc<dyn ConvertEngine> = Arc::new(SubtitleEngine);
    let step = |to| Step {
        engine: engine.clone(),
        to,
    };
    for output in [Format::Srt, Format::Vtt] {
        table.add(ConversionRow {
            inputs: INPUTS
                .into_iter()
                .filter(|input| *input != output)
                .collect(),
            output,
            steps: vec![step(output)],
            options: Vec::new(),
            combine: None,
        });
    }
    table.add(ConversionRow {
        inputs: INPUTS.to_vec(),
        output: Format::Txt,
        steps: vec![step(Format::Srt), step(Format::Txt)],
        options: Vec::new(),
        combine: None,
    });
}

struct SubtitleEngine;

#[async_trait]
impl ConvertEngine for SubtitleEngine {
    async fn convert(
        &self,
        ctx: &JobContext,
        input: &Path,
        from: Format,
        to: Format,
        _options: &OptionValues,
        output: &Path,
    ) -> Result<(), OpError> {
        let codec = match (from, to) {
            (Format::Srt, Format::Txt) => {
                let srt = tokio::fs::read_to_string(input).await?;
                return Ok(tokio::fs::write(output, dialogue(&srt)).await?);
            }
            (_, Format::Srt) => "srt",
            (_, Format::Vtt) => "webvtt",
            _ => return Err(OpError::Unsupported),
        };
        let mut args = os_args(&["-i"]);
        args.push(input.into());
        args.extend(os_args(&["-map", "0:s:0", "-c:s", codec, "-f", codec]));
        args.push(output.into());
        super::run(ctx.sidecars(), &args, None, ctx.cancel_token(), |_| {}).await
    }
}

/// The text lines of every cue in `srt`, without cue numbers, timings or styling tags.
fn dialogue(srt: &str) -> String {
    let mut text = String::new();
    let mut in_cue_text = false;
    for line in srt.lines().map(str::trim) {
        if line.is_empty() {
            in_cue_text = false;
        } else if !in_cue_text {
            in_cue_text = line.contains("-->");
        } else {
            let line = strip_markup(line);
            if !line.trim().is_empty() {
                text.push_str(line.trim());
                text.push('\n');
            }
        }
    }
    text
}

/// Removes HTML-style tags such as `<i>` and ASS override blocks such as `{\an8}`, keeping a lone `<` or `{`.
fn strip_markup(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find(['<', '{']) {
        let (before, markup) = rest.split_at(start);
        text.push_str(before);
        let next = markup[1..].chars().next();
        let end = match (markup.as_bytes()[0], next) {
            (b'<', Some(c)) if c.is_ascii_alphabetic() || c == '/' => markup.find('>'),
            (b'{', Some('\\')) => markup.find('}'),
            _ => None,
        };
        match end {
            Some(end) => rest = &markup[end + 1..],
            None => {
                text.push_str(&markup[..1]);
                rest = &markup[1..];
            }
        }
    }
    text.push_str(rest);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialogue_keeps_every_cue_line_without_numbers_or_timings() {
        let srt = "1\n00:00:01,000 --> 00:00:02,500\n<i>Hello</i> there\nsecond <b>line</b>\n\n\
                   2\n00:00:03,000 --> 00:00:04,000\n42\n\n";
        assert_eq!(dialogue(srt), "Hello there\nsecond line\n42\n");
    }

    #[test]
    fn dialogue_reads_windows_line_endings() {
        let srt = "1\r\n00:00:01,000 --> 00:00:02,000\r\nOne\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nTwo\r\n";
        assert_eq!(dialogue(srt), "One\nTwo\n");
    }

    #[test]
    fn markup_is_removed_but_plain_brackets_stay() {
        assert_eq!(
            strip_markup(r##"{\an8}<font color="#ff0000">Red</font> & a < b {x}"##),
            "Red & a < b {x}"
        );
        assert_eq!(strip_markup("x <b and {\\i1"), "x <b and {\\i1");
    }

    #[test]
    fn cues_with_only_markup_leave_no_empty_lines() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\n{\\an8}<i></i>\nText\n";
        assert_eq!(dialogue(srt), "Text\n");
    }
}
