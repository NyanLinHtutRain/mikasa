import type { MouseEventHandler } from "react";
import styles from "./CategoryCard.module.css";
import type { TileFocus } from "./Grid";
import Icon from "./Icon";

type Props = {
  icon: string;
  label: string;
  description: string;
  onClick: MouseEventHandler<HTMLButtonElement>;
  focus?: TileFocus;
  featured?: boolean;
};

export default function CategoryCard({
  icon,
  label,
  description,
  onClick,
  focus,
  featured = false,
}: Props) {
  return (
    <button
      type="button"
      className={featured ? `${styles.card} ${styles.featured}` : styles.card}
      aria-label={`${label}. ${description}`}
      onClick={onClick}
      {...focus}
    >
      <span className={styles.chip}>
        <Icon name={icon} size={22} />
      </span>
      <span className={styles.text}>
        <span className={styles.title}>{label}</span>
        <span className={styles.description}>{description}</span>
      </span>
    </button>
  );
}
