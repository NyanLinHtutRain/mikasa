import { expect, test } from "vitest";
import {
  arrowHead,
  boxBetween,
  centerBox,
  centerShape,
  defaultPen,
} from "./marks";

const size = { width: 400, height: 300 };

test("boxes between corners are whole pixels inside the image", () => {
  expect(boxBetween({ x: 50.6, y: 10.2 }, { x: 10.4, y: 40.5 }, size)).toEqual({
    x: 10,
    y: 10,
    width: 41,
    height: 31,
  });
  expect(boxBetween({ x: 390, y: 290 }, { x: 500, y: 400 }, size)).toEqual({
    x: 390,
    y: 290,
    width: 10,
    height: 10,
  });
  expect(boxBetween({ x: 5, y: 5 }, { x: 5, y: 20 }, size)).toBeNull();
});

test("the arrow head grows with the line and stops at the tip", () => {
  const head = arrowHead({ x: 0, y: 0 }, { x: 100, y: 0 }, 5);
  expect(head?.base).toEqual([80, 0]);
  expect(head?.corners).toEqual([
    [100, 0],
    [80, 12],
    [80, -12],
  ]);
  expect(arrowHead({ x: 0, y: 0 }, { x: 6, y: 0 }, 1)?.base).toEqual([0, 0]);
  expect(arrowHead({ x: 3, y: 3 }, { x: 3, y: 3 }, 4)).toBeNull();
});

test("pens start at sizes that suit the image", () => {
  expect(defaultPen(size)).toMatchObject({ lineSize: 2, textSize: 16 });
  const large = defaultPen({ width: 6000, height: 4000 });
  expect(large).toMatchObject({ lineSize: 30, textSize: 240 });
});

test("shapes added from the keyboard sit in the middle", () => {
  const pen = defaultPen(size);
  expect(centerBox(size)).toEqual({ x: 150, y: 113, width: 100, height: 75 });
  expect(centerShape({ ...pen, tool: "arrow" }, size)).toEqual({
    kind: {
      type: "arrow",
      from: { x: 150, y: 113 },
      to: { x: 250, y: 188 },
    },
    color: "#ff0000",
    size: 2,
  });
  expect(centerShape({ ...pen, tool: "text", text: " " }, size)).toBeNull();
  expect(centerShape({ ...pen, tool: "freehand" }, size)).toBeNull();
});
