import type { PointerEvent } from "react";
import { strings } from "../../strings";
import styles from "../MediaEditor.module.css";
import { formatTime, type Marks } from "./marks";

type Props = {
  duration: number;
  time: number;
  peaks: number[] | null;
  marks: Marks;
  onSeek: (time: number) => void;
};

const percent = (time: number, duration: number) =>
  `${duration > 0 ? (time / duration) * 100 : 0}%`;

/** Draws one bar per peak, mirrored around the middle line. */
function wavePath(peaks: number[]) {
  return peaks
    .map((peak, i) => `M${i + 0.5} ${50 - peak * 50}V${50 + peak * 50}`)
    .join("");
}

/** The playhead slider with the waveform and the marked ranges and points behind it. */
export default function Timeline({
  duration,
  time,
  peaks,
  marks,
  onSeek,
}: Props) {
  const labels = strings.media;

  function seekTo(event: PointerEvent<HTMLDivElement>) {
    const box = event.currentTarget.getBoundingClientRect();
    if (box.width === 0) return;
    onSeek(((event.clientX - box.left) / box.width) * duration);
  }

  return (
    <div
      role="slider"
      tabIndex={0}
      aria-label={labels.position}
      aria-valuemin={0}
      aria-valuemax={duration}
      aria-valuenow={time}
      aria-valuetext={labels.at(formatTime(time), formatTime(duration))}
      className={styles.timeline}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture?.(event.pointerId);
        seekTo(event);
      }}
      onPointerMove={(event) => {
        if (event.buttons === 1) seekTo(event);
      }}
    >
      {peaks && (
        <svg
          className={styles.wave}
          viewBox={`0 0 ${peaks.length} 100`}
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <path d={wavePath(peaks)} />
        </svg>
      )}
      {marks.ranges.map((range) => (
        <span
          key={`${range.start}-${range.end}`}
          className={styles.range}
          style={{
            left: percent(range.start, duration),
            width: percent(range.end - range.start, duration),
          }}
        />
      ))}
      {marks.points.map((point) => (
        <span
          key={point}
          className={styles.point}
          style={{ left: percent(point, duration) }}
        />
      ))}
      {marks.start !== null && (
        <span
          className={styles.inPoint}
          style={{ left: percent(marks.start, duration) }}
        />
      )}
      <span
        className={styles.playhead}
        style={{ left: percent(time, duration) }}
      />
    </div>
  );
}
