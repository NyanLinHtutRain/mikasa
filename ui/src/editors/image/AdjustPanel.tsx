import { strings } from "../../strings";
import styles from "../ImageEditor.module.css";
import { type AdjustValues, sliders } from "./adjust";

type Props = {
  adjust: AdjustValues;
  onChange: (adjust: AdjustValues) => void;
};

export default function AdjustPanel({ adjust, onChange }: Props) {
  return (
    <>
      {sliders.map(({ key, min, max, step, format }) => (
        <label key={key} className={styles.field}>
          <span className={styles.sliderLabel}>
            {strings.adjustLabels[key]}
            <span aria-hidden>{format(adjust[key])}</span>
          </span>
          <input
            type="range"
            min={min}
            max={max}
            step={step}
            value={adjust[key]}
            aria-valuetext={format(adjust[key])}
            onChange={(event) =>
              onChange({ ...adjust, [key]: Number(event.target.value) })
            }
          />
        </label>
      ))}
    </>
  );
}
