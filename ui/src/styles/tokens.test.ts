import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

const tokens = readFileSync(`${import.meta.dirname}/tokens.css`, "utf8");

type Palette = Record<string, string>;

function palette(css: string): Palette {
  const colors = css.matchAll(/--color-([\w-]+):\s*(#[0-9a-f]{6});/gi);
  return Object.fromEntries(Array.from(colors, ([, name, hex]) => [name, hex]));
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((start) => {
    const channel = Number.parseInt(hex.slice(start, start + 2), 16) / 255;
    return channel <= 0.04045
      ? channel / 12.92
      : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

const [lightCss, darkCss] = tokens.split("@media (prefers-color-scheme: dark)");
const light = palette(lightCss);
const themes = { light, dark: { ...light, ...palette(darkCss) } };

test.each(Object.entries(themes))(
  "%s theme text meets WCAG AA",
  (_, colors) => {
    const pairs = ["text", "text-muted", "accent", "danger"].flatMap((fg) =>
      ["bg", "surface"].map((bg) => [fg, bg]),
    );
    pairs.push(
      ["bg", "accent"],
      ["text", "surface-tint"],
      ["accent", "accent-soft"],
      ["on-accent", "accent"],
    );
    for (const [fg, bg] of pairs) {
      const ratio = contrast(colors[fg], colors[bg]);
      expect(ratio, `${fg} on ${bg}`).toBeGreaterThanOrEqual(4.5);
    }
  },
);
test("the brand colors are exactly mahogany and rose", () => {
  expect(light.mahogany).toBe("#8e1523");
  expect(light.rose).toBe("#f3b6b6");
});
