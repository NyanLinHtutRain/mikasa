//! File, stream and chapter tags as ffprobe reads them, for the Metadata tool.
use super::probe::{MediaInfo, failed, ffprobe, parse};
use mikasa_core::errors::OpError;
use mikasa_core::sidecar::Sidecars;
use serde::Deserialize;
use serde::de::IgnoredAny;
use std::collections::BTreeMap;
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// The tags of a file and of each of its streams, keyed as the container stores them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tags {
    pub file: BTreeMap<String, String>,
    /// One map per stream, in stream order.
    pub streams: Vec<BTreeMap<String, String>>,
    pub chapters: usize,
}

/// Like [`probe`](super::probe::probe), also reading the tags and counting the chapters.
pub async fn probe_tags(
    sidecars: &Sidecars,
    input: &Path,
    cancel: &CancellationToken,
) -> Result<(MediaInfo, Tags), OpError> {
    let json = ffprobe(sidecars, input, &["-show_chapters"], cancel).await?;
    Ok((
        parse(&json).map_err(failed)?,
        parse_tags(&json).map_err(failed)?,
    ))
}

fn parse_tags(json: &str) -> serde_json::Result<Tags> {
    let output: TagOutput = serde_json::from_str(json)?;
    Ok(Tags {
        file: output.format.tags,
        streams: output
            .streams
            .into_iter()
            .map(|stream| stream.tags)
            .collect(),
        chapters: output.chapters.len(),
    })
}

#[derive(Deserialize)]
struct TagOutput {
    #[serde(default)]
    streams: Vec<Tagged>,
    #[serde(default)]
    format: Tagged,
    #[serde(default)]
    chapters: Vec<IgnoredAny>,
}

#[derive(Deserialize, Default)]
struct Tagged {
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_chapters_are_read() {
        let json = r#"{
            "streams": [{"codec_type": "audio", "tags": {"title": "Song"}}, {"codec_type": "video"}],
            "chapters": [{"id": 0}, {"id": 1}],
            "format": {"tags": {"artist": "Ada", "date": "2024"}}
        }"#;
        let tags = parse_tags(json).unwrap();
        assert_eq!(tags.file.get("artist").map(String::as_str), Some("Ada"));
        assert_eq!(tags.streams.len(), 2);
        assert_eq!(
            tags.streams[0].get("title").map(String::as_str),
            Some("Song")
        );
        assert!(tags.streams[1].is_empty());
        assert_eq!(tags.chapters, 2);
    }
}
