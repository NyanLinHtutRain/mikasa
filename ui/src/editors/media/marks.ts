export type Range = { start: number; end: number };

/** Ranges and points on the timeline; `start` is an in point waiting for its out point. */
export type Marks = { ranges: Range[]; points: number[]; start: number | null };

export const noMarks: Marks = { ranges: [], points: [], start: null };

export function clampTime(time: number, duration: number) {
  return Math.min(Math.max(time, 0), duration);
}

export function markIn(marks: Marks, time: number): Marks {
  return { ...marks, start: time };
}

export function canMarkOut(marks: Marks, time: number) {
  return marks.start !== null && time > marks.start;
}

/** Closes the waiting in point into a range ending at `time`. */
export function markOut(marks: Marks, time: number): Marks {
  const { start } = marks;
  if (start === null || !canMarkOut(marks, time)) return marks;
  if (marks.ranges.some((r) => r.start === start && r.end === time)) {
    return { ...marks, start: null };
  }
  const ranges = [...marks.ranges, { start, end: time }];
  ranges.sort((a, b) => a.start - b.start);
  return { ...marks, ranges, start: null };
}

export function addPoint(marks: Marks, time: number): Marks {
  if (marks.points.includes(time)) return marks;
  const points = [...marks.points, time].sort((a, b) => a - b);
  return { ...marks, points };
}

export function removeRange(marks: Marks, index: number): Marks {
  return { ...marks, ranges: marks.ranges.filter((_, i) => i !== index) };
}

export function removePoint(marks: Marks, index: number): Marks {
  return { ...marks, points: marks.points.filter((_, i) => i !== index) };
}

/** `m:ss.t`, with hours when the time reaches one. */
export function formatTime(seconds: number) {
  const tenths = Math.round(seconds * 10);
  const hours = Math.floor(tenths / 36000);
  const minutes = Math.floor(tenths / 600) % 60;
  const rest = ((tenths % 600) / 10).toFixed(1).padStart(4, "0");
  return hours
    ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}`
    : `${minutes}:${rest}`;
}
