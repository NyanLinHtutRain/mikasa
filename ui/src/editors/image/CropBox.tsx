import type { KeyboardEvent, PointerEvent } from "react";
import type { Crop } from "../../bindings";
import { strings } from "../../strings";
import styles from "../ImageEditor.module.css";
import {
  type Corner,
  moveCrop,
  type Ratio,
  resizeCrop,
  type Size,
} from "./crop";

type Props = {
  crop: Crop;
  size: Size;
  ratio: Ratio;
  onChange: (crop: Crop) => void;
};

const corners: Corner[] = ["nw", "ne", "sw", "se"];
const arrows: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

const percent = (part: number, whole: number) => `${(part / whole) * 100}%`;

/** The crop rectangle over the preview: drag to move, drag a corner to resize, arrows to nudge. */
export default function CropBox({ crop, size, ratio, onChange }: Props) {
  function drag(event: PointerEvent<HTMLElement>, corner: Corner | null) {
    const stage = event.currentTarget
      .closest("[data-stage]")
      ?.getBoundingClientRect();
    if (!stage?.width) return;
    event.preventDefault();
    event.stopPropagation();
    const scale = size.width / stage.width;
    const start = { x: event.clientX, y: event.clientY, crop };
    function onMove(move: globalThis.PointerEvent) {
      const dx = (move.clientX - start.x) * scale;
      const dy = (move.clientY - start.y) * scale;
      onChange(
        corner
          ? resizeCrop(start.crop, corner, dx, dy, ratio, size)
          : moveCrop(start.crop, dx, dy, size),
      );
    }
    function onUp() {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    }
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  function nudge(event: KeyboardEvent) {
    const direction = arrows[event.key];
    if (!direction) return;
    event.preventDefault();
    const step = event.shiftKey ? 10 : 1;
    onChange(moveCrop(crop, direction[0] * step, direction[1] * step, size));
  }

  return (
    <button
      type="button"
      aria-label={strings.cropArea}
      className={styles.cropBox}
      style={{
        left: percent(crop.x, size.width),
        top: percent(crop.y, size.height),
        width: percent(crop.width, size.width),
        height: percent(crop.height, size.height),
      }}
      onKeyDown={nudge}
      onPointerDown={(event) => drag(event, null)}
    >
      {corners.map((corner) => (
        <span
          key={corner}
          aria-hidden
          className={`${styles.handle} ${styles[corner]}`}
          onPointerDown={(event) => drag(event, corner)}
        />
      ))}
    </button>
  );
}
