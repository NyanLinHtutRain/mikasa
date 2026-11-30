import type { Point, Rect, Shape, ShapeKind } from "../../bindings";
import type { Size } from "./crop";

export type ShapeTool = ShapeKind["type"];

export const shapeTools: ShapeTool[] = [
  "text",
  "rectangle",
  "arrow",
  "freehand",
];

/** The annotate tab's current tool and style. */
export type Pen = {
  tool: ShapeTool;
  color: string;
  lineSize: number;
  textSize: number;
  text: string;
};

export const SIZE_MAX = 1000;

const clamp = (value: number, max: number) => Math.min(Math.max(value, 0), max);

export function coords(point: Point): [number, number] {
  return [point.x ?? 0, point.y ?? 0];
}

export function clampPoint(x: number, y: number, size: Size): Point {
  return { x: clamp(x, size.width), y: clamp(y, size.height) };
}

/** Starting sizes that look the same on small and large images. */
export function defaultPen(size: Size): Pen {
  const longest = Math.max(size.width, size.height);
  return {
    tool: "rectangle",
    color: "#ff0000",
    lineSize: Math.min(SIZE_MAX, Math.max(2, Math.round(longest / 200))),
    textSize: Math.min(SIZE_MAX, Math.max(12, Math.round(longest / 25))),
    text: "",
  };
}

export function penSize(pen: Pen) {
  return pen.tool === "text" ? pen.textSize : pen.lineSize;
}

/** The whole-pixel box between two corners, or `null` when it is empty. */
export function boxBetween(from: Point, to: Point, size: Size): Rect | null {
  const [x1, y1] = coords(from);
  const [x2, y2] = coords(to);
  const x = Math.floor(clamp(Math.min(x1, x2), size.width));
  const y = Math.floor(clamp(Math.min(y1, y2), size.height));
  const width = Math.ceil(clamp(Math.max(x1, x2), size.width)) - x;
  const height = Math.ceil(clamp(Math.max(y1, y2), size.height)) - y;
  return width > 0 && height > 0 ? { x, y, width, height } : null;
}

/** A box a quarter of the image's size in its middle, for keyboard users. */
export function centerBox(size: Size): Rect {
  const width = Math.max(1, Math.round(size.width / 4));
  const height = Math.max(1, Math.round(size.height / 4));
  return {
    x: Math.round((size.width - width) / 2),
    y: Math.round((size.height - height) / 2),
    width,
    height,
  };
}

/** The pen's shape placed in the middle of the image, or `null` for freehand and empty text. */
export function centerShape(pen: Pen, size: Size): Shape | null {
  const box = centerBox(size);
  const from = { x: box.x, y: box.y };
  const to = { x: box.x + box.width, y: box.y + box.height };
  const kinds: Record<ShapeTool, ShapeKind | null> = {
    text: pen.text.trim() ? { type: "text", at: from, text: pen.text } : null,
    rectangle: { type: "rectangle", from, to },
    arrow: { type: "arrow", from, to },
    freehand: null,
  };
  const kind = kinds[pen.tool];
  return kind && { kind, color: pen.color, size: penSize(pen) };
}

/** The arrow's head as the backend draws it: where the line ends and the triangle's corners. */
export function arrowHead(from: Point, to: Point, width: number) {
  const [x1, y1] = coords(from);
  const [x2, y2] = coords(to);
  const length = Math.hypot(x2 - x1, y2 - y1);
  if (length < 1) return null;
  const head = Math.min(Math.max(width * 4, 12), length);
  const [ux, uy] = [(x2 - x1) / length, (y2 - y1) / length];
  const base: [number, number] = [x2 - ux * head, y2 - uy * head];
  const half = head * 0.6;
  const corners: [number, number][] = [
    [x2, y2],
    [base[0] - uy * half, base[1] + ux * half],
    [base[0] + uy * half, base[1] - ux * half],
  ];
  return { base, corners };
}
