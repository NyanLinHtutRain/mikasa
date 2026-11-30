import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./FileList.module.css";
import Icon from "./Icon";
export default function FileList() {
  const files = useStore((state) => state.files);
  const removeFile = useStore((state) => state.removeFile);
  return (
    <ul aria-label={strings.files} className={styles.list}>
      {files.map((file) => (
        <li key={file.path} className={styles.file}>
          <span className={styles.name}>{file.name}</span>
          {file.reason && <span className={styles.reason}>{file.reason}</span>}
          <button
            type="button"
            className={styles.remove}
            aria-label={strings.remove(file.name)}
            onClick={() => removeFile(file.path)}
          >
            <Icon name="X" size={16} />
          </button>
        </li>
      ))}
    </ul>
  );
}
