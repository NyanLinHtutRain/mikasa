import { useEffect, useState } from "react";
import { commands, type PasteSupport } from "../../bindings";
import { strings } from "../../strings";
import styles from "./SettingField.module.css";

/** Explains what to do on systems where the hotkey cannot paste yet. */
export default function PasteSupportNote() {
  const [support, setSupport] = useState<PasteSupport | null>(null);
  useEffect(() => {
    void commands.pasteSupport().then(setSupport);
  }, []);
  if (support === "needsPermission") {
    return <p className={styles.value}>{strings.accessibilityNeeded}</p>;
  }
  if (support !== "unavailable") return null;
  return (
    <p className={styles.value}>
      {strings.desktopShortcut} <code>{strings.cleanClipboardCommand}</code>
    </p>
  );
}
