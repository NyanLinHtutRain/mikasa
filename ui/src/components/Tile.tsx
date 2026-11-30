import type { MouseEventHandler } from "react";
import type { TileFocus } from "./Grid";
import Icon from "./Icon";
import styles from "./Tile.module.css";

type Props = {
  icon: string;
  label: string;
  onClick: MouseEventHandler<HTMLButtonElement>;
  focus: TileFocus;
};
export default function Tile({ icon, label, onClick, focus }: Props) {
  return (
    <button type="button" className={styles.tile} onClick={onClick} {...focus}>
      <Icon name={icon} />
      <span>{label}</span>
    </button>
  );
}
