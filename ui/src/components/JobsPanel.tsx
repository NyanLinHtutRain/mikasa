import { isFinished } from "../state/jobs";
import { useStore } from "../state/store";
import { strings } from "../strings";
import JobRow from "./JobRow";
import styles from "./JobsPanel.module.css";

export default function JobsPanel() {
  const order = useStore((state) => state.jobOrder);
  const hasFinished = useStore((state) =>
    state.jobOrder.some((id) => isFinished(state.jobsById[id])),
  );
  const clearFinished = useStore((state) => state.clearFinished);
  if (order.length === 0) return null;
  return (
    <section aria-label={strings.jobs} className={styles.panel}>
      <header className={styles.header}>
        <h2 className={styles.title}>{strings.jobs}</h2>
        {hasFinished && (
          <button
            type="button"
            className={styles.button}
            onClick={clearFinished}
          >
            {strings.clearFinished}
          </button>
        )}
      </header>
      <ul className={styles.list}>
        {order.map((id) => (
          <JobRow key={id} id={id} />
        ))}
      </ul>
    </section>
  );
}
