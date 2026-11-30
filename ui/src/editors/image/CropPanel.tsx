import type { Crop } from "../../bindings";
import { strings } from "../../strings";
import styles from "../ImageEditor.module.css";
import {
  fitRatio,
  type Ratio,
  ratios,
  type Size,
  setHeight,
  setWidth,
} from "./crop";

type Props = {
  crop: Crop;
  size: Size;
  ratio: Ratio;
  onCrop: (crop: Crop) => void;
  onRatio: (ratio: Ratio) => void;
};

export default function CropPanel({
  crop,
  size,
  ratio,
  onCrop,
  onRatio,
}: Props) {
  const selected = ratios.findIndex((choice) => choice.value === ratio);
  function changeSide(value: string, side: typeof setWidth) {
    const number = Number(value);
    if (value !== "" && Number.isFinite(number)) {
      onCrop(side(crop, number, ratio, size));
    }
  }
  return (
    <>
      <label className={styles.field}>
        {strings.aspectRatio}
        <select
          value={selected}
          onChange={(event) => {
            const next = ratios[Number(event.target.value)]?.value ?? null;
            onRatio(next);
            onCrop(fitRatio(crop, next, size));
          }}
        >
          {ratios.map((choice, index) => (
            <option key={choice.label} value={index}>
              {choice.label}
            </option>
          ))}
        </select>
      </label>
      <label className={styles.field}>
        {strings.cropWidth}
        <input
          type="number"
          min={1}
          max={size.width}
          value={crop.width}
          onChange={(event) => changeSide(event.target.value, setWidth)}
        />
      </label>
      <label className={styles.field}>
        {strings.cropHeight}
        <input
          type="number"
          min={1}
          max={size.height}
          value={crop.height}
          onChange={(event) => changeSide(event.target.value, setHeight)}
        />
      </label>
      <p className={styles.hint}>{strings.cropHint}</p>
    </>
  );
}
