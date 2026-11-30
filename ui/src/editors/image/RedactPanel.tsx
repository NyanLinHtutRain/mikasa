import type { RedactStyle } from "../../bindings";
import { strings } from "../../strings";
import styles from "../ImageEditor.module.css";

type Props = {
  style: RedactStyle;
  onStyle: (style: RedactStyle) => void;
  onAdd: () => void;
  onUndo: (() => void) | null;
};

const redactStyles: RedactStyle[] = ["fill", "blur"];

export default function RedactPanel({ style, onStyle, onAdd, onUndo }: Props) {
  return (
    <>
      <fieldset className={styles.choices}>
        <legend>{strings.redactStyle}</legend>
        {redactStyles.map((choice) => (
          <label key={choice}>
            <input
              type="radio"
              name="redact-style"
              checked={style === choice}
              onChange={() => onStyle(choice)}
            />
            {strings.redactStyles[choice]}
          </label>
        ))}
      </fieldset>
      <div className={styles.actions}>
        <button type="button" className={styles.button} onClick={onAdd}>
          {strings.addToMiddle}
        </button>
        <button
          type="button"
          className={styles.button}
          disabled={!onUndo}
          onClick={() => onUndo?.()}
        >
          {strings.undo}
        </button>
      </div>
      <p className={styles.hint}>{strings.redactHint}</p>
    </>
  );
}
