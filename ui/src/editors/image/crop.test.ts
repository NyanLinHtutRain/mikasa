import { expect, test } from "vitest";
import {
  fitRatio,
  fullCrop,
  moveCrop,
  resizeCrop,
  setHeight,
  setWidth,
} from "./crop";

const size = { width: 400, height: 300 };

test("a fixed ratio fits the largest centered box", () => {
  expect(fitRatio(fullCrop(size), 1, size)).toEqual({
    x: 50,
    y: 0,
    width: 300,
    height: 300,
  });
  expect(fitRatio(fullCrop(size), 16 / 9, size)).toEqual({
    x: 0,
    y: 38,
    width: 400,
    height: 225,
  });
  expect(fitRatio(fullCrop(size), null, size)).toEqual(fullCrop(size));
});

test("a locked ratio makes width and height follow each other", () => {
  const square = fitRatio(fullCrop(size), 1, size);
  expect(setWidth(square, 120, 1, size)).toMatchObject({
    width: 120,
    height: 120,
  });
  expect(setHeight(square, 90, 4 / 3, size)).toMatchObject({
    width: 120,
    height: 90,
  });
  expect(setWidth(square, 1000, 1, size)).toMatchObject({
    width: 300,
    height: 300,
  });
});

test("a free crop changes one side only", () => {
  expect(setWidth(fullCrop(size), 100, null, size)).toEqual({
    x: 0,
    y: 0,
    width: 100,
    height: 300,
  });
});

test("dragging a corner keeps the ratio and the opposite corner", () => {
  const crop = { x: 100, y: 100, width: 100, height: 100 };
  expect(resizeCrop(crop, "se", 50, 10, 1, size)).toEqual({
    x: 100,
    y: 100,
    width: 150,
    height: 150,
  });
  expect(resizeCrop(crop, "nw", -500, -500, 1, size)).toEqual({
    x: 0,
    y: 0,
    width: 200,
    height: 200,
  });
  expect(resizeCrop(crop, "ne", 20, -30, null, size)).toEqual({
    x: 100,
    y: 70,
    width: 120,
    height: 130,
  });
});

test("moving stays inside the image", () => {
  const crop = { x: 10, y: 10, width: 100, height: 100 };
  expect(moveCrop(crop, -50, 500, size)).toEqual({
    x: 0,
    y: 200,
    width: 100,
    height: 100,
  });
});
