import { fireEvent, render } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import DrawLayer, { type DrawMode } from "./DrawLayer";
import { defaultPen, type Pen } from "./marks";

const size = { width: 400, height: 300 };

/** Renders the layer at half the image's size, so screen pixels double. */
function layer(mode: DrawMode) {
  const onShape = vi.fn();
  const onRedaction = vi.fn();
  const { container } = render(
    <DrawLayer
      size={size}
      mode={mode}
      onShape={onShape}
      onRedaction={onRedaction}
    />,
  );
  const element = container.firstElementChild as HTMLElement;
  element.getBoundingClientRect = () => new DOMRect(10, 20, 200, 150);
  return { element, onShape, onRedaction };
}

function drag(element: HTMLElement, points: [number, number][]) {
  const [[x, y], ...rest] = points;
  fireEvent.pointerDown(element, { clientX: x, clientY: y });
  for (const [clientX, clientY] of rest) {
    fireEvent.pointerMove(window, { clientX, clientY });
  }
  fireEvent.pointerUp(window);
}

const pen = (changes: Partial<Pen>): DrawMode => ({
  tab: "annotate",
  pen: { ...defaultPen(size), ...changes },
});

test("dragging draws a rectangle in image pixels", () => {
  const { element, onShape } = layer(pen({ tool: "rectangle" }));
  drag(element, [
    [20, 30],
    [60, 70],
    [110, 95],
  ]);
  expect(onShape).toHaveBeenCalledOnce();
  expect(onShape.mock.lastCall?.[0]).toEqual({
    kind: { type: "rectangle", from: { x: 20, y: 20 }, to: { x: 200, y: 150 } },
    color: "#ff0000",
    size: 2,
  });
});

test("a click without a drag draws no arrow", () => {
  const { element, onShape } = layer(pen({ tool: "arrow" }));
  drag(element, [[20, 30]]);
  expect(onShape).not.toHaveBeenCalled();
});

test("freehand keeps every point and stays inside the image", () => {
  const { element, onShape } = layer(pen({ tool: "freehand", lineSize: 7 }));
  drag(element, [
    [10, 20],
    [50, 60],
    [400, 400],
  ]);
  expect(onShape.mock.lastCall?.[0]).toMatchObject({
    kind: {
      type: "freehand",
      points: [
        { x: 0, y: 0 },
        { x: 80, y: 80 },
        { x: 400, y: 300 },
      ],
    },
    size: 7,
  });
});

test("a click places text at its top-left corner", () => {
  const { element, onShape } = layer(pen({ tool: "text", text: "Note" }));
  fireEvent.pointerDown(element, { clientX: 60, clientY: 70 });
  expect(onShape.mock.lastCall?.[0]).toEqual({
    kind: { type: "text", at: { x: 100, y: 100 }, text: "Note" },
    color: "#ff0000",
    size: 16,
  });
});

test("dragging on the redact tab adds a box", () => {
  const { element, onRedaction } = layer({ tab: "redact", style: "blur" });
  drag(element, [
    [60, 70],
    [30, 40],
  ]);
  expect(onRedaction.mock.lastCall?.[0]).toEqual({
    area: { x: 40, y: 40, width: 60, height: 60 },
    style: "blur",
  });
});
