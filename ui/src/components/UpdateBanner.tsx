import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./AppShell.module.css";
export default function UpdateBanner() {
  const version = useStore((state) => state.updateVersion);
  const installing = useStore((state) => state.installingUpdate);
  const installUpdate = useStore((state) => state.installUpdate);
  const dismissUpdate = useStore((state) => state.dismissUpdate);
  if (!version) return null;
  return (
    <div role="status" className={styles.update}>
      {installing ? (
        <p>{strings.installingUpdate(version)}</p>
      ) : (
        <>
          <p>{strings.updateAvailable(version)}</p>
          <button
            type="button"
            className={styles.button}
            onClick={() => installUpdate()}
          >
            {strings.installUpdate}
          </button>
          <button
            type="button"
            className={styles.button}
            onClick={dismissUpdate}
          >
            {strings.later}
          </button>
        </>
      )}
    </div>
  );
}
