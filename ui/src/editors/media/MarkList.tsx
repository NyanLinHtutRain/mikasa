import { strings } from "../../strings";
import styles from "../MediaEditor.module.css";
import { formatTime, type Marks } from "./marks";

type Props = {
  marks: Marks;
  onRemoveRange: (index: number) => void;
  onRemovePoint: (index: number) => void;
};

/** The marked ranges and points as a list, each with a Remove button. */
export default function MarkList({
  marks,
  onRemoveRange,
  onRemovePoint,
}: Props) {
  const labels = strings.media;
  const items = [
    ...marks.ranges.map((range, index) => ({
      key: `range-${range.start}-${range.end}`,
      name: labels.range(formatTime(range.start), formatTime(range.end)),
      remove: () => onRemoveRange(index),
    })),
    ...marks.points.map((point, index) => ({
      key: `point-${point}`,
      name: labels.point(formatTime(point)),
      remove: () => onRemovePoint(index),
    })),
  ];
  if (items.length === 0) return null;
  return (
    <ul aria-label={labels.marks} className={styles.marks}>
      {items.map((item) => (
        <li key={item.key} className={styles.mark}>
          {item.name}
          <button
            type="button"
            className={styles.button}
            aria-label={strings.remove(item.name)}
            onClick={item.remove}
          >
            {labels.removeMark}
          </button>
        </li>
      ))}
    </ul>
  );
}
