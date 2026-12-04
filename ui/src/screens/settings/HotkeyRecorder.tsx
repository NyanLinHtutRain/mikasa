import { type KeyboardEvent, useState } from "react";
import { displayHotkey, isMac } from "../../hotkey";
import { strings } from "../../strings";
import styles from "./SettingField.module.css";

type Props = {
  id: string;
  labelId: string;
  value: string | null;
  onChange: (value: string | null) => void;
};

const modifierKeys = new Set(["Shift", "Control", "Alt", "Meta"]);

/** The Tauri accelerator for a key press, or `null` while only modifiers are held. */
function accelerator(event: KeyboardEvent): string | null {
  if (modifierKeys.has(event.key)) return null;
  const modifiers = [
    (isMac ? event.metaKey : event.ctrlKey) && "CommandOrControl",
    isMac && event.ctrlKey && "Control",
    !isMac && event.metaKey && "Super",
    event.altKey && "Alt",
    event.shiftKey && "Shift",
  ].filter((modifier) => modifier !== false);
  // A hotkey without a modifier would take over a key the user types with.
  if (modifiers.length === 0) return null;
  return [...modifiers, event.code.replace(/^(Key|Digit)/, "")].join("+");
}

export default function HotkeyRecorder({
  id,
  labelId,
  value,
  onChange,
}: Props) {
  const [recording, setRecording] = useState(false);
  function onKeyDown(event: KeyboardEvent) {
    if (!recording) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") {
      setRecording(false);
      return;
    }
    const next = accelerator(event);
    if (next) {
      onChange(next);
      setRecording(false);
    }
  }
  return (
    <span className={styles.row}>
      <button
        id={id}
        type="button"
        aria-labelledby={`${labelId} ${id}`}
        aria-pressed={recording}
        onClick={() => setRecording(true)}
        onBlur={() => setRecording(false)}
        onKeyDown={onKeyDown}
      >
        {recording
          ? strings.pressKeys
          : value
            ? displayHotkey(value)
            : strings.hotkeyOff}
      </button>
      <button
        type="button"
        disabled={value === null}
        onClick={() => onChange(null)}
      >
        {strings.turnOffHotkey}
      </button>
    </span>
  );
}
