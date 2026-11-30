use super::presets::{AudioCodec, VideoCodec};
use mikasa_core::catalog::Format;

/// An output container: its muxer, the codecs it can take as they are, and what to encode otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Container {
    /// The `-f` muxer name; outputs are written to temp paths, so ffmpeg cannot guess it.
    pub muxer: &'static str,
    /// `None` for audio-only containers.
    pub video: Option<VideoCodec>,
    pub audio: AudioCodec,
    copy_video: &'static [&'static str],
    copy_audio: &'static [&'static str],
}

/// What to do with one source stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action<C> {
    Copy,
    Encode(C),
}

impl Container {
    /// The container for an ffmpeg output format.
    pub fn of(format: Format) -> Option<Container> {
        use AudioCodec as A;
        use VideoCodec as V;
        let (muxer, video, audio, copy_video, copy_audio): (_, _, _, &[&str], &[&str]) =
            match format {
                Format::Mp4 => ("mp4", Some(V::H264), A::Aac, MP4_VIDEO, MP4_AUDIO),
                Format::Mov => ("mov", Some(V::H264), A::Aac, MOV_VIDEO, MOV_AUDIO),
                Format::Mkv => ("matroska", Some(V::H264), A::Aac, MKV_VIDEO, MKV_AUDIO),
                Format::Webm => ("webm", Some(V::Vp9), A::Opus, &["vp8", "vp9", "av1"], OGG),
                Format::Avi => ("avi", Some(V::Mpeg4), A::Mp3, AVI_VIDEO, AVI_AUDIO),
                Format::Wmv => ("asf", Some(V::Wmv2), A::Wma, &["wmv1", "wmv2"], WMA),
                Format::Mp3 => ("mp3", None, A::Mp3, &[], &["mp3"]),
                Format::M4a => ("ipod", None, A::Aac, &[], &["aac", "alac"]),
                Format::Wav => ("wav", None, A::PcmLe, &[], WAV),
                Format::Flac => ("flac", None, A::Flac, &[], &["flac"]),
                Format::Ogg => ("ogg", None, A::Vorbis, &[], &["vorbis", "opus", "flac"]),
                Format::Opus => ("opus", None, A::Opus, &[], &["opus"]),
                Format::Aiff => ("aiff", None, A::PcmBe, &[], &["pcm_s16be", "pcm_s24be"]),
                Format::Wma => ("asf", None, A::Wma, &[], WMA),
                Format::Alac => ("ipod", None, A::Alac, &[], &["alac"]),
                _ => return None,
            };
        Some(Container {
            muxer,
            video,
            audio,
            copy_video,
            copy_audio,
        })
    }

    /// Copy a video stream of `codec` when the container takes it; `None` when it carries no video.
    pub fn video_action(&self, codec: &str) -> Option<Action<VideoCodec>> {
        let encode = self.video?;
        Some(action(self.copy_video, codec, encode))
    }

    pub fn audio_action(&self, codec: &str) -> Action<AudioCodec> {
        action(self.copy_audio, codec, self.audio)
    }
}

fn action<C>(copyable: &[&str], codec: &str, encode: C) -> Action<C> {
    if copyable.contains(&codec) {
        Action::Copy
    } else {
        Action::Encode(encode)
    }
}

const MP4_VIDEO: &[&str] = &["h264", "hevc", "mpeg4", "av1"];
const MP4_AUDIO: &[&str] = &["aac", "mp3", "alac", "ac3"];
const MOV_VIDEO: &[&str] = &["h264", "hevc", "mpeg4", "prores", "mjpeg"];
const MOV_AUDIO: &[&str] = &["aac", "mp3", "alac", "pcm_s16le", "pcm_s16be", "pcm_s24le"];
const MKV_VIDEO: &[&str] = &["h264", "hevc", "vp8", "vp9", "av1", "mpeg4", "mpeg2video"];
const MKV_AUDIO: &[&str] = &[
    "aac",
    "mp3",
    "opus",
    "vorbis",
    "flac",
    "alac",
    "ac3",
    "eac3",
    "pcm_s16le",
    "pcm_s24le",
];
const AVI_VIDEO: &[&str] = &["mpeg4", "mjpeg"];
const AVI_AUDIO: &[&str] = &["mp3", "ac3", "pcm_s16le"];
const OGG: &[&str] = &["opus", "vorbis"];
const WMA: &[&str] = &["wmav1", "wmav2"];
const WAV: &[&str] = &["pcm_s16le", "pcm_s24le", "pcm_f32le"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_codecs_are_copied_and_others_encoded() {
        let mp4 = Container::of(Format::Mp4).unwrap();
        assert_eq!(mp4.video_action("h264"), Some(Action::Copy));
        assert_eq!(
            mp4.video_action("vp9"),
            Some(Action::Encode(VideoCodec::H264))
        );
        assert_eq!(mp4.audio_action("aac"), Action::Copy);
        assert_eq!(mp4.audio_action("opus"), Action::Encode(AudioCodec::Aac));
        let webm = Container::of(Format::Webm).unwrap();
        assert_eq!(
            webm.video_action("h264"),
            Some(Action::Encode(VideoCodec::Vp9))
        );
        assert_eq!(webm.audio_action("vorbis"), Action::Copy);
    }

    #[test]
    fn audio_containers_carry_no_video() {
        let mp3 = Container::of(Format::Mp3).unwrap();
        assert_eq!(mp3.video_action("h264"), None);
        assert_eq!(mp3.audio_action("aac"), Action::Encode(AudioCodec::Mp3));
        assert_eq!(Container::of(Format::M4a).unwrap().muxer, "ipod");
    }

    #[test]
    fn every_container_copies_what_it_encodes() {
        for &format in Format::ALL {
            let Some(container) = Container::of(format) else {
                continue;
            };
            assert_eq!(container.audio_action(container.audio.name()), Action::Copy);
            if let Some(video) = container.video {
                assert_eq!(container.video_action(video.name()), Some(Action::Copy));
            }
        }
        assert_eq!(Container::of(Format::Gif), None);
    }
}
