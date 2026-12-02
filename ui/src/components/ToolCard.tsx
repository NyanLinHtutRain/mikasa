import { type MouseEventHandler, useId } from "react";
import { strings } from "../strings";
import type { TileFocus } from "./Grid";
import Icon from "./Icon";
import styles from "./ToolCard.module.css";

type Props = {
  icon: string;
  label: string;
  description: string;
  missingEngines: string;
  selected: boolean;
  onClick: MouseEventHandler<HTMLButtonElement>;
  focus: TileFocus;
};

export default function ToolCard({
  icon,
  label,
  description,
  missingEngines,
  selected,
  onClick,
  focus,
}: Props) {
  const descriptionId = useId();
  const needsEngine = missingEngines !== "";
  return (
    <button
      type="button"
      className={styles.card}
      aria-current={selected || undefined}
      aria-describedby={descriptionId}
      onClick={onClick}
      {...focus}
    >
      <span className={styles.chip}>
        <Icon name={icon} size={20} />
      </span>
      <span className={styles.text}>
        <span className={styles.title}>{label}</span>
        <span
          id={descriptionId}
          className={styles.description}
          aria-hidden="true"
        >
          {description}
          {needsEngine && ` ${strings.needsEngine(missingEngines)}.`}
        </span>
      </span>
    </button>
  );
}
