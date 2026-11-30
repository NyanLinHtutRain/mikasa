import { useEffect, useState } from "react";
import { type Cleaned_Serialize as Cleaned, commands } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./CleanPaste.module.css";
import settingsStyles from "./Settings.module.css";
import { cleanPasteFields } from "./settings/fields";
import SettingField from "./settings/SettingField";

// Lets the sandboxed preview follow the system light or dark theme without styles.
const colorScheme = '<meta name="color-scheme" content="light dark">';

export default function CleanPaste() {
  const settings = useStore((state) => state.settings);
  const loadSettings = useStore((state) => state.loadSettings);
  const updateSetting = useStore((state) => state.updateSetting);
  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);
  return (
    <section className={settingsStyles.settings}>
      <h2>{strings.cleanPaste}</h2>
      {settings && (
        <>
          <HowTo hotkey={settings.cleanHotkey} />
          <section className={settingsStyles.group}>
            <h3>{strings.settings}</h3>
            {cleanPasteFields.map((field) => (
              <SettingField
                key={field.key}
                field={field}
                settings={settings}
                onChange={updateSetting}
              />
            ))}
          </section>
          <TryIt />
        </>
      )}
    </section>
  );
}

function HowTo({ hotkey }: { hotkey: string | null }) {
  return (
    <section className={styles.card}>
      <h3>{strings.howToUse}</h3>
      <ol className={styles.steps}>
        <li>{strings.howToCopy}</li>
        <li>{hotkey ? strings.howToHotkey(hotkey) : strings.howToNoHotkey}</li>
        <li>{strings.howToTray}</li>
      </ol>
    </section>
  );
}

function TryIt() {
  const showError = useStore((state) => state.showError);
  const [preview, setPreview] = useState<Cleaned | null>();
  async function previewClipboard() {
    const result = await commands.previewClean();
    if (result.status === "ok") setPreview(result.data);
    else showError(result.error.message);
  }
  return (
    <section className={settingsStyles.group}>
      <h3>{strings.tryIt}</h3>
      <p className={styles.hint}>{strings.tryItHint}</p>
      <div>
        <button type="button" onClick={() => void previewClipboard()}>
          {strings.previewClipboard}
        </button>
      </div>
      {preview === null && <p role="status">{strings.nothingToPreview}</p>}
      {preview?.html != null && (
        <iframe
          className={styles.preview}
          title={strings.cleanedPreview}
          sandbox=""
          srcDoc={colorScheme + preview.html}
        />
      )}
      {preview && preview.html == null && (
        <textarea
          className={styles.preview}
          aria-label={strings.cleanedPreview}
          readOnly
          value={preview.text}
        />
      )}
    </section>
  );
}
