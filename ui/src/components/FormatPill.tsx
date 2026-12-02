import { type MouseEventHandler, useId } from "react";
import { strings } from "../strings";
import styles from "./FormatPill.module.css";
import type { TileFocus } from "./Grid";

type Props = {
  label: string;
  missingEngines: string;
  selected: boolean;
  onClick: MouseEventHandler<HTMLButtonElement>;
  focus: TileFocus;
};

export default function FormatPill({
  label,
  missingEngines,
  selected,
  onClick,
  focus,
}: Props) {
  const hintId = useId();
  const needsEngine = missingEngines !== "";
  return (
    <button
      type="button"
      className={needsEngine ? `${styles.pill} ${styles.muted}` : styles.pill}
      aria-current={selected || undefined}
      aria-describedby={needsEngine ? hintId : undefined}
      onClick={onClick}
      {...focus}
    >
      {label}
      {needsEngine && (
        <small id={hintId} className={styles.hint} aria-hidden="true">
          {strings.needsEngine(missingEngines)}
        </small>
      )}
    </button>
  );
}
