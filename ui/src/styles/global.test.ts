import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

const global = readFileSync(`${import.meta.dirname}/global.css`, "utf8");

test("form controls inherit the body font", () => {
  expect(global).toMatch(
    /button,\s*input,\s*select,\s*textarea\s*\{\s*font:\s*inherit;\s*\}/,
  );
});
