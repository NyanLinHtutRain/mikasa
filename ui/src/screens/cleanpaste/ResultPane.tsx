import type { Cleaned_Serialize as Cleaned } from "../../bindings";
import { strings } from "../../strings";
import styles from "./ResultPane.module.css";

// The sandboxed result gets the system theme and a sans font. The standard-mode doctype
// makes tables inherit that font. The chosen font, if any, is inside the cleaned HTML.
const frameStart =
  '<!doctype html><meta name="color-scheme" content="light dark">' +
  "<body style=\"margin:12px;font:14px/1.5 system-ui,-apple-system,'Segoe UI',sans-serif\">";

export default function ResultPane({ cleaned }: { cleaned: Cleaned | null }) {
  if (cleaned?.html != null) {
    return (
      <iframe
        className={styles.result}
        title={strings.resultLabel}
        sandbox=""
        srcDoc={frameStart + cleaned.html}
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
