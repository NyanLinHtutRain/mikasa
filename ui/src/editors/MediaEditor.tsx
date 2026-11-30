import { convertFileSrc } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import {
  commands,
  type MediaPreview,
  type MediaRanges_Deserialize,
  type OperationDescriptor_Serialize,
} from "../bindings";
import OptionField from "../components/OptionField";
import {
  initialValues,
  isVisible,
  panelFields,
  submittedValues,
} from "../components/optionValues";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./MediaEditor.module.css";
import MarkList from "./media/MarkList";
import {
  addPoint,
  canMarkOut,
  clampTime,
  formatTime,
  type Marks,
  markIn,
  markOut,
  noMarks,
  removePoint,
  removeRange,
} from "./media/marks";
import Timeline from "./media/Timeline";
import { useMediaKeys } from "./media/useMediaKeys";

type Props = { descriptor: OperationDescriptor_Serialize };

const labels = strings.media;

/** Plays one video or audio file on a timeline where the user marks ranges and points. */
export default function MediaEditor({ descriptor }: Props) {
  const files = useStore((state) => state.files);
  const file = files[0];
  const navigate = useStore((state) => state.navigate);
  const startOperation = useStore((state) => state.startOperation);
  const [preview, setPreview] = useState<MediaPreview | null>(null);
  const [peaks, setPeaks] = useState<number[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [time, setTime] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [marks, setMarks] = useState<Marks>(noMarks);
  const fields = panelFields(descriptor);
  const [values, setValues] = useState(() => initialValues(fields, 1));
  const player = useRef<HTMLMediaElement>(null);
  const duration = preview?.duration ?? 0;

  useEffect(() => {
    if (!file) return;
    let current = true;
    void (async () => {
      const result = await commands.previewMedia(file.path);
      if (!current) return;
      if (result.status === "error") return setError(result.error.message);
      setPreview(result.data);
      if (result.data.video) return;
      const wave = await commands.mediaWaveform(file.path);
      if (current && wave.status === "ok") {
        setPeaks(wave.data.map((peak) => peak ?? 0));
      }
    })();
    return () => {
      current = false;
    };
  }, [file]);

  function seek(to: number) {
    const next = clampTime(to, duration);
    if (player.current) player.current.currentTime = next;
    setTime(next);
  }

  function togglePlay() {
    const media = player.current;
    if (!media) return;
    if (media.paused) void media.play();
    else media.pause();
  }

  useMediaKeys({
    togglePlay,
    seekBy: (delta) => seek(time + delta),
    seekTo: seek,
    markIn: () => setMarks(markIn(marks, time)),
    markOut: () => setMarks(markOut(marks, time)),
    close: () => navigate("files"),
  });

  async function save() {
    const key = descriptor.options.find((f) => f.kind.type === "edit")?.key;
    if (!key) return;
    const value = {
      ranges: marks.ranges,
      points: marks.points,
      current: clampTime(time, duration),
    } satisfies MediaRanges_Deserialize;
    const failure = await startOperation(descriptor.id, {
      ...submittedValues(fields, values),
      [key]: { kind: "edit", value },
    });
    if (failure) setError(failure);
    else navigate("files");
  }

  const Player = preview?.video ? "video" : "audio";
  return (
    <section aria-label={descriptor.label} className={styles.editor}>
      <header className={styles.header}>
        <h2 className={styles.title}>{file?.name ?? descriptor.label}</h2>
        <button
          type="button"
          className={styles.button}
          onClick={() => navigate("files")}
        >
          {strings.cancel}
        </button>
        <button
          type="button"
          className={styles.save}
          disabled={!preview}
          onClick={() => void save()}
        >
          {strings.save}
        </button>
      </header>
      {error && (
        <p role="alert" className={styles.error}>
          {error}
        </p>
      )}
      {preview ? (
        <>
          <Player
            ref={(element: HTMLMediaElement | null) => {
              player.current = element;
            }}
            src={convertFileSrc(preview.path)}
            aria-label={file?.name}
            className={styles.player}
            onPlay={() => setPlaying(true)}
            onPause={() => setPlaying(false)}
            onTimeUpdate={(event) => setTime(event.currentTarget.currentTime)}
          />
          <Timeline
            duration={duration}
            time={time}
            peaks={peaks}
            marks={marks}
            onSeek={seek}
          />
          <div className={styles.controls}>
            <button
              type="button"
              className={styles.button}
              onClick={togglePlay}
            >
              {playing ? labels.pause : labels.play}
            </button>
            <span className={styles.time}>
              {labels.at(formatTime(time), formatTime(duration))}
            </span>
            <button
              type="button"
              className={styles.button}
              onClick={() => setMarks(markIn(marks, time))}
            >
              {labels.markIn}
            </button>
            <button
              type="button"
              className={styles.button}
              disabled={!canMarkOut(marks, time)}
              onClick={() => setMarks(markOut(marks, time))}
            >
              {labels.markOut}
            </button>
            <button
              type="button"
              className={styles.button}
              onClick={() => setMarks(addPoint(marks, time))}
            >
              {labels.addPoint}
            </button>
          </div>
          <p className={styles.hint}>{labels.hint}</p>
          {fields.length > 0 && (
            <div className={styles.options}>
              {fields
                .filter((field) => isVisible(field, values))
                .map((field) => (
                  <OptionField
                    key={field.key}
                    field={field}
                    value={values[field.key]}
                    files={files}
                    onChange={(value) =>
                      setValues((current) => ({
                        ...current,
                        [field.key]: value,
                      }))
                    }
                  />
                ))}
            </div>
          )}
          <MarkList
            marks={marks}
            onRemoveRange={(index) => setMarks(removeRange(marks, index))}
            onRemovePoint={(index) => setMarks(removePoint(marks, index))}
          />
        </>
      ) : (
        !error && <p role="status">{labels.loading}</p>
      )}
    </section>
  );
}
