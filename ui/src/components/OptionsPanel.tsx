import { openUrl } from "@tauri-apps/plugin-opener";
import { type FormEvent, useEffect, useRef, useState } from "react";
import type { ListedOperation_Serialize } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import OptionField from "./OptionField";
import styles from "./OptionsPanel.module.css";
import {
  initialValues,
  isVisible,
  panelFields,
  submittedValues,
} from "./optionValues";

type Props = {
  listed: ListedOperation_Serialize;
  onClose: () => void;
};
export default function OptionsPanel({ listed, onClose }: Props) {
  const { descriptor, missingEngines } = listed;
  const files = useStore((state) => state.files);
  const engines = useStore((state) => state.engines);
  const startOperation = useStore((state) => state.startOperation);
  const showError = useStore((state) => state.showError);
  const fields = panelFields(descriptor);
  const [values, setValues] = useState(() =>
    initialValues(fields, files.length),
  );
  const [error, setError] = useState<string | null>(null);
  const formRef = useRef<HTMLFormElement>(null);
  useEffect(() => {
    formRef.current
      ?.querySelector<HTMLElement>("input, select, button:not(:disabled)")
      ?.focus();
  }, []);
  const missing = missingEngines
    .map((id) => engines.find((engine) => engine.id === id)?.label ?? id)
    .join(", ");
  const installLinks = engines.flatMap(({ id, label, installUrl }) =>
    missingEngines.includes(id) && installUrl
      ? [{ id, label, installUrl }]
      : [],
  );
  async function start(event: FormEvent) {
    event.preventDefault();
    if (missing) return;
    const failure = await startOperation(
      descriptor.id,
      submittedValues(fields, values),
    );
    if (failure) setError(failure);
    else onClose();
  }
  return (
    <form
      ref={formRef}
      aria-label={descriptor.label}
      className={styles.panel}
      onSubmit={start}
      onKeyDown={(event) => {
        if (event.key === "Escape") onClose();
      }}
    >
      <h2 className={styles.title}>{descriptor.label}</h2>
      {fields
        .filter((field) => isVisible(field, values))
        .map((field) => (
          <OptionField
            key={field.key}
            field={field}
            value={values[field.key]}
            files={files}
            onChange={(value) =>
              setValues((current) => ({ ...current, [field.key]: value }))
            }
          />
        ))}
      <div className={styles.actions}>
        {missing ? (
          <>
            <p className={styles.note}>{strings.installEngine(missing)}</p>
            {installLinks.map(({ id, label, installUrl }) => (
              <button
                key={id}
                type="button"
                className={styles.button}
                onClick={() =>
                  openUrl(installUrl).catch(() => showError(strings.linkFailed))
                }
              >
                {strings.getEngine(label)}
              </button>
            ))}
          </>
        ) : (
          <button type="submit" className={styles.start}>
            {strings.start}
          </button>
        )}
        <button type="button" className={styles.button} onClick={onClose}>
          {strings.close}
        </button>
      </div>
      {error && (
        <p role="alert" className={styles.error}>
          {error}
        </p>
      )}
    </form>
  );
}
