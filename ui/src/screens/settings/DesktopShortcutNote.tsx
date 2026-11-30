import { useEffect, useState } from "react";
import { commands, type PasteSupport } from "../../bindings";
import { strings } from "../../strings";
import styles from "./SettingField.module.css";

/** Explains the desktop shortcut on systems where the hotkey cannot paste. */
export default function DesktopShortcutNote() {
  const [support, setSupport] = useState<PasteSupport | null>(null);
  useEffect(() => {
    void commands.pasteSupport().then(setSupport);
  }, []);
  if (support !== "unavailable") return null;
  return (
    <p className={styles.value}>
      {strings.desktopShortcut} <code>{strings.cleanClipboardCommand}</code>
    </p>
  );
}
