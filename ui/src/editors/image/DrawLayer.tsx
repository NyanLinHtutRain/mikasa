import { type PointerEvent, useState } from "react";
import type { Point, Redaction, RedactStyle, Shape } from "../../bindings";
import styles from "../ImageEditor.module.css";
import type { Size } from "./crop";
import MarkLayer from "./MarkLayer";
import { boxBetween, clampPoint, type Pen, penSize } from "./marks";

export type DrawMode =
  | { tab: "annotate"; pen: Pen }
  | { tab: "redact"; style: RedactStyle };

type Props = {
  size: Size;
  mode: DrawMode;
  onShape: (shape: Shape) => void;
  onRedaction: (redaction: Redaction) => void;
};

type Pointer = { clientX: number; clientY: number };

/** Turns drags on the preview into shapes or redaction boxes, showing each one while drawn. */
export default function DrawLayer({ size, mode, onShape, onRedaction }: Props) {
  const [draft, setDraft] = useState<Shape | Redaction | null>(null);

  function start(event: PointerEvent<HTMLDivElement>) {
    const box = event.currentTarget.getBoundingClientRect();
    if (!box.width || !box.height) return;
    event.preventDefault();
    const at = ({ clientX, clientY }: Pointer) =>
      clampPoint(
        ((clientX - box.left) * size.width) / box.width,
        ((clientY - box.top) * size.height) / box.height,
        size,
      );
    const from = at(event);
    if (mode.tab === "redact") {
      const { style } = mode;
      track(
        at,
        (to) => {
          const area = boxBetween(from, to, size);
          return area && { area, style };
        },
        onRedaction,
      );
      return;
    }
    const { pen } = mode;
    const style = { color: pen.color, size: penSize(pen) };
    if (pen.tool === "text") {
      if (pen.text.trim()) {
        onShape({ kind: { type: "text", at: from, text: pen.text }, ...style });
      }
      return;
    }
    const points = [from];
    track(
      at,
      (to): Shape | null => {
        if (pen.tool === "freehand") {
          if (to !== from) points.push(to);
          return { kind: { type: "freehand", points: [...points] }, ...style };
        }
        if (to.x === from.x && to.y === from.y) return null;
        const kind =
          pen.tool === "arrow"
            ? ({ type: "arrow", from, to } as const)
            : ({ type: "rectangle", from, to } as const);
        return { kind, ...style };
      },
      onShape,
    );
    function track<T extends Shape | Redaction>(
      position: (pointer: Pointer) => Point,
      build: (to: Point) => T | null,
      commit: (mark: T) => void,
    ) {
      let latest = build(from);
      setDraft(latest);
      function onMove(move: globalThis.PointerEvent) {
        latest = build(position(move));
        setDraft(latest);
      }
      function onUp() {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        setDraft(null);
        if (latest) commit(latest);
      }
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    }
  }

  const drafts = draft
    ? "area" in draft
      ? { shapes: [], redactions: [draft] }
      : { shapes: [draft], redactions: [] }
    : null;
  return (
    <div className={styles.drawLayer} onPointerDown={start}>
      {drafts && <MarkLayer size={size} {...drafts} />}
    </div>
  );
}
