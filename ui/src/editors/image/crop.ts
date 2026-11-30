import type { Crop } from "../../bindings";
import { strings } from "../../strings";

export type Size = { width: number; height: number };
export type Corner = "nw" | "ne" | "sw" | "se";

/** Width divided by height; `null` is a free crop. */
export type Ratio = number | null;

export const ratios: { label: string; value: Ratio }[] = [
  { label: strings.freeRatio, value: null },
  { label: "1:1", value: 1 },
  { label: "4:3", value: 4 / 3 },
  { label: "16:9", value: 16 / 9 },
  { label: "3:2", value: 3 / 2 },
];

const clamp = (value: number, min: number, max: number) =>
  Math.min(Math.max(value, min), max);

export function fullCrop(size: Size): Crop {
  return { x: 0, y: 0, width: size.width, height: size.height };
}

/** The largest crop of `ratio` centered on `crop`, or `crop` itself when the ratio is free. */
export function fitRatio(crop: Crop, ratio: Ratio, size: Size): Crop {
  if (ratio === null) return crop;
  const fitsWidth = size.height * ratio <= size.width;
  const width = fitsWidth ? Math.round(size.height * ratio) : size.width;
  const height = fitsWidth ? size.height : Math.round(size.width / ratio);
  const centerX = crop.x + crop.width / 2;
  const centerY = crop.y + crop.height / 2;
  return {
    x: Math.round(clamp(centerX - width / 2, 0, size.width - width)),
    y: Math.round(clamp(centerY - height / 2, 0, size.height - height)),
    width,
    height,
  };
}

export function moveCrop(crop: Crop, dx: number, dy: number, size: Size) {
  return {
    ...crop,
    x: Math.round(clamp(crop.x + dx, 0, size.width - crop.width)),
    y: Math.round(clamp(crop.y + dy, 0, size.height - crop.height)),
  };
}

/** Sets the crop's width, keeping its top-left corner; the height follows a fixed ratio. */
export function setWidth(crop: Crop, width: number, ratio: Ratio, size: Size) {
  const max =
    ratio === null ? size.width - crop.x : maxWidth(crop, ratio, size);
  const next = clamp(Math.round(width), 1, max);
  return {
    ...crop,
    width: next,
    height:
      ratio === null ? crop.height : Math.max(1, Math.round(next / ratio)),
  };
}

/** Sets the crop's height, keeping its top-left corner; the width follows a fixed ratio. */
export function setHeight(
  crop: Crop,
  height: number,
  ratio: Ratio,
  size: Size,
) {
  if (ratio !== null) return setWidth(crop, height * ratio, ratio, size);
  const next = clamp(Math.round(height), 1, size.height - crop.y);
  return { ...crop, height: next };
}

function maxWidth(crop: Crop, ratio: number, size: Size) {
  return Math.floor(
    Math.min(size.width - crop.x, (size.height - crop.y) * ratio),
  );
}

/** Drags `corner` by `dx`, `dy` while the opposite corner stays put. */
export function resizeCrop(
  crop: Crop,
  corner: Corner,
  dx: number,
  dy: number,
  ratio: Ratio,
  size: Size,
): Crop {
  const west = corner === "nw" || corner === "sw";
  const north = corner === "nw" || corner === "ne";
  const anchorX = west ? crop.x + crop.width : crop.x;
  const anchorY = north ? crop.y + crop.height : crop.y;
  const roomX = west ? anchorX : size.width - anchorX;
  const roomY = north ? anchorY : size.height - anchorY;
  let width = Math.round(clamp(crop.width + (west ? -dx : dx), 1, roomX));
  let height = Math.round(clamp(crop.height + (north ? -dy : dy), 1, roomY));
  if (ratio !== null) {
    width = Math.max(1, Math.floor(Math.min(width, roomY * ratio)));
    height = clamp(Math.round(width / ratio), 1, roomY);
  }
  return {
    x: west ? anchorX - width : anchorX,
    y: north ? anchorY - height : anchorY,
    width,
    height,
  };
}
