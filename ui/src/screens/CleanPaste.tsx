import { useEffect, useId, useMemo, useState } from "react";
import {
  type CleanRequest_Deserialize as CleanRequest,
  type CleanStyle,
  commands,
} from "../bindings";
import { displayHotkey } from "../hotkey";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./CleanPaste.module.css";
import PasteBox from "./cleanpaste/PasteBox";
import ResultPane from "./cleanpaste/ResultPane";
import { saveAsWord } from "./cleanpaste/saveAsWord";
import { emptySource, type Source } from "./cleanpaste/source";
import { useCleaned } from "./cleanpaste/useCleaned";
import { FontSelect, NumberInput } from "./settings/SettingField";

const cleanStyles = Object.keys(strings.cleanStyles) as CleanStyle[];

export default function CleanPaste() {
  const settings = useStore((state) => state.settings);
  const loadSettings = useStore((state) => state.loadSettings);
  const navigate = useStore((state) => state.navigate);
  const [source, setSource] = useState<Source>(emptySource);
  const [style, setStyle] = useState<CleanStyle | null>(null);
  const [font, setFont] = useState<string | null | undefined>(undefined);
  const [fontSize, setFontSize] = useState<number | null | undefined>(
    undefined,
  );
  const [announcement, setAnnouncement] = useState("");
  const ids = { style: useId(), font: useId(), size: useId() };

  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  const request = useMemo<CleanRequest>(
    () => ({
      html: source.html,
      text: source.text,
      style: style ?? settings?.cleanStyle ?? "richText",
      font: font === undefined ? (settings?.cleanFont ?? null) : font,
      fontSize:
        fontSize === undefined ? (settings?.cleanFontSize ?? null) : fontSize,
    }),
    [source, style, font, fontSize, settings],
  );
  const cleaned = useCleaned(request, source.text.trim() !== "");

  async function copy(plainOnly: boolean) {
    const result = await commands.copyCleaned(request, plainOnly);
    if (result.status === "error") setAnnouncement(result.error.message);
    else if (!result.data) setAnnouncement(strings.nothingToCopy);
    else setAnnouncement(strings.copied);
  }

  async function saveWord() {
    if (settings)
      setAnnouncement(await saveAsWord(request, settings.outputLocation));
  }
  if (!settings) return null;
  return (
    <section className={styles.screen}>
      <h2>{strings.cleanPaste}</h2>
      <p className={styles.hint}>{strings.cleanPasteHint}</p>
      <div className={styles.columns}>
        <div className={styles.column}>
          <h3>{strings.pasteHere}</h3>
          <PasteBox onChange={setSource} />
        </div>
        <div className={styles.column}>
          <h3>{strings.cleanedResult}</h3>
          <div className={styles.controls}>
            <div className={styles.field}>
              <label htmlFor={ids.font}>
                {strings.settingLabels.cleanFont}
              </label>
              <FontSelect
                id={ids.font}
                value={request.font ?? null}
                onChange={setFont}
              />
            </div>
            <div className={styles.field}>
              <label htmlFor={ids.size}>
                {strings.settingLabels.cleanFontSize}
              </label>
              <NumberInput
                id={ids.size}
                value={request.fontSize ?? null}
                min={1}
                placeholder={strings.keepTargetSize}
                onChange={setFontSize}
              />
            </div>
            <div className={styles.field}>
              <label htmlFor={ids.style}>
                {strings.settingLabels.cleanStyle}
              </label>
              <select
                id={ids.style}
                value={request.style}
                onChange={(event) => {
                  const next = cleanStyles.find(
                    (s) => s === event.target.value,
                  );
                  if (next) setStyle(next);
                }}
              >
                {cleanStyles.map((option) => (
                  <option key={option} value={option}>
                    {strings.cleanStyles[option]}
                  </option>
                ))}
              </select>
            </div>
          </div>
          <ResultPane cleaned={cleaned} />
          <div className={styles.actions}>
            <button
              type="button"
              className={styles.primary}
              disabled={!cleaned}
              onClick={() => void copy(false)}
            >
              {strings.copyCleaned}
            </button>
            <button
              type="button"
              disabled={!cleaned}
              onClick={() => void copy(true)}
            >
              {strings.copyPlain}
            </button>
            <button
              type="button"
              disabled={!cleaned}
              onClick={() => void saveWord()}
            >
              {strings.saveAsWord}
            </button>
            <span role="status" className={styles.status}>
              {announcement}
            </span>
          </div>
        </div>
      </div>
      <p className={styles.hint}>
        {strings.advancedNote(
          settings.cleanHotkey && displayHotkey(settings.cleanHotkey),
        )}{" "}
        <button
          type="button"
          className={styles.link}
          onClick={() => navigate("settings")}
        >
          {strings.openSettings}
        </button>
      </p>
    </section>
  );
}
