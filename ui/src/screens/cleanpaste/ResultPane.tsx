import type { Cleaned_Serialize as Cleaned } from "../../bindings";
import { strings } from "../../strings";
import styles from "./ResultPane.module.css";

// Lets the sandboxed result follow the system light or dark theme without styles.
const colorScheme = '<meta name="color-scheme" content="light dark">';

export default function ResultPane({ cleaned }: { cleaned: Cleaned | null }) {
  if (cleaned?.html != null) {
    return (
      <iframe
        className={styles.result}
        title={strings.resultLabel}
        sandbox=""
        srcDoc={colorScheme + cleaned.html}
      />
    );
  }
  return (
    <textarea
      className={styles.result}
      aria-label={strings.resultLabel}
      placeholder={strings.resultPlaceholder}
      readOnly
      value={cleaned?.text ?? ""}
    />
  );
}
