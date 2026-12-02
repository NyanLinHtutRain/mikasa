import type { MouseEventHandler } from "react";
import styles from "./ActionButton.module.css";
import type { TileFocus } from "./Grid";
import Icon from "./Icon";

type Props = {
  icon: string;
  label: string;
  onClick: MouseEventHandler<HTMLButtonElement>;
  focus: TileFocus;
};

export default function ActionButton({ icon, label, onClick, focus }: Props) {
  return (
    <button
      type="button"
      className={styles.action}
      onClick={onClick}
      {...focus}
    >
      <Icon name={icon} size={16} />
      <span>{label}</span>
    </button>
  );
}
