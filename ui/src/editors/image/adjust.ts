import { strings } from "../../strings";

export type AdjustValues = {
  brightness: number;
  contrast: number;
  saturation: number;
  exposure: number;
};

export const neutral: AdjustValues = {
  brightness: 1,
  contrast: 1,
  saturation: 1,
  exposure: 0,
};

const percent = (value: number) => `${Math.round(value * 100)}%`;
const stops = (value: number) => strings.exposureStops(value.toFixed(1));

export const sliders: {
  key: keyof AdjustValues;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
}[] = [
  { key: "brightness", min: 0, max: 2, step: 0.01, format: percent },
  { key: "contrast", min: 0, max: 2, step: 0.01, format: percent },
  { key: "saturation", min: 0, max: 2, step: 0.01, format: percent },
  { key: "exposure", min: -2, max: 2, step: 0.1, format: stops },
];

/** The same filter chain the backend applies at full resolution. */
export function cssFilter(adjust: AdjustValues) {
  return [
    `brightness(${2 ** adjust.exposure})`,
    `brightness(${adjust.brightness})`,
    `contrast(${adjust.contrast})`,
    `saturate(${adjust.saturation})`,
  ].join(" ");
}
