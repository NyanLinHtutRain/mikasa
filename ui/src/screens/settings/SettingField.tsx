import { open } from "@tauri-apps/plugin-dialog";
import { type ReactNode, useEffect, useId, useState } from "react";
import {
  type CleanStyle,
  commands,
  type OutputLocation,
  type Settings_Serialize as Settings,
} from "../../bindings";
import type { SettingKey } from "../../state/settings";
import { strings } from "../../strings";
import type { FieldSpec } from "./fields";
import HotkeyRecorder from "./HotkeyRecorder";
import PasteSupportNote from "./PasteSupportNote";
import styles from "./SettingField.module.css";

type Props = {
  field: FieldSpec;
  settings: Settings;
  onChange: <K extends SettingKey>(key: K, value: Settings[K]) => void;
};

const cleanStyles = Object.keys(strings.cleanStyles) as CleanStyle[];
const manualConcurrency = 2;

export default function SettingField({ field, settings, onChange }: Props) {
  const id = useId();
  const label = strings.settingLabels[field.key];
  switch (field.kind) {
    case "toggle":
      return (
        <Toggle
          label={label}
          checked={settings[field.key]}
          onChange={(checked) => onChange(field.key, checked)}
        />
      );
    case "number":
      return (
        <Labelled id={id} label={label}>
          <NumberInput
            id={id}
            value={settings[field.key]}
            min={field.min}
            max={field.max}
            integer={field.integer}
            placeholder={field.optional ? strings.keepTargetSize : undefined}
            onChange={(value) => {
              if (value !== null || field.optional) onChange(field.key, value);
            }}
          />
        </Labelled>
      );
    case "select":
      return (
        <Labelled id={id} label={label}>
          <select
            id={id}
            value={settings.cleanStyle}
            onChange={(event) => {
              const style = cleanStyles.find((s) => s === event.target.value);
              if (style) onChange("cleanStyle", style);
            }}
          >
            {cleanStyles.map((style) => (
              <option key={style} value={style}>
                {strings.cleanStyles[style]}
              </option>
            ))}
          </select>
        </Labelled>
      );
    case "folder":
      return (
        <OutputLocationField
          label={label}
          value={settings.outputLocation}
          onChange={(value) => onChange("outputLocation", value)}
        />
      );
    case "font":
      return (
        <Labelled id={id} label={label}>
          <FontSelect
            id={id}
            value={settings.cleanFont}
            onChange={(value) => onChange("cleanFont", value)}
          />
        </Labelled>
      );
    case "hotkey":
      return (
        <Labelled id={id} label={label}>
          <HotkeyRecorder
            id={id}
            labelId={`${id}-label`}
            value={settings.cleanHotkey}
            onChange={(value) => onChange("cleanHotkey", value)}
          />
          <PasteSupportNote />
        </Labelled>
      );
    case "concurrency":
      return (
        <fieldset className={styles.group}>
          <legend>{label}</legend>
          <Toggle
            label={strings.automatic}
            checked={settings.concurrency === null}
            onChange={(auto) =>
              onChange("concurrency", auto ? null : manualConcurrency)
            }
          />
          {settings.concurrency !== null && (
            <NumberInput
              label={label}
              value={settings.concurrency}
              min={1}
              integer
              onChange={(value) => {
                if (value !== null) onChange("concurrency", value);
              }}
            />
          )}
        </fieldset>
      );
    case "program":
      return (
        <ProgramField
          label={label}
          value={settings.libreOfficePath}
          onChange={(value) => onChange("libreOfficePath", value)}
        />
      );
  }
}

type LabelledProps = { id: string; label: string; children: ReactNode };
function Labelled({ id, label, children }: LabelledProps) {
  return (
    <div className={styles.field}>
      <label id={`${id}-label`} htmlFor={id}>
        {label}
      </label>
      {children}
    </div>
  );
}

type ToggleProps = {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
};
function Toggle({ label, checked, onChange }: ToggleProps) {
  return (
    <label className={styles.row}>
      <input
        type="checkbox"
        role="switch"
        aria-checked={checked}
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
      <span>{label}</span>
    </label>
  );
}

type NumberInputProps = {
  id?: string;
  label?: string;
  value: number | null;
  min: number;
  max?: number;
  integer?: boolean;
  placeholder?: string;
  onChange: (value: number | null) => void;
};
/** Keeps what the user types and reports only values the setting accepts. */
export function NumberInput({ id, label, value, ...props }: NumberInputProps) {
  const { min, max, integer, placeholder, onChange } = props;
  const [draft, setDraft] = useState<string | null>(null);
  const accepts = (next: number) =>
    Number.isFinite(next) &&
    next >= min &&
    (max === undefined || next <= max) &&
    (!integer || Number.isInteger(next));
  return (
    <input
      id={id}
      aria-label={label}
      type="number"
      min={min}
      max={max}
      step={integer ? 1 : "any"}
      placeholder={placeholder}
      value={draft ?? value ?? ""}
      onChange={(event) => {
        setDraft(event.target.value);
        const next = event.target.valueAsNumber;
        if (event.target.value === "") onChange(null);
        else if (accepts(next)) onChange(next);
      }}
      onBlur={() => setDraft(null)}
    />
  );
}

type OutputLocationProps = {
  label: string;
  value: OutputLocation;
  onChange: (value: OutputLocation) => void;
};
function OutputLocationField({ label, value, onChange }: OutputLocationProps) {
  const folder = value === "nextToOriginal" ? null : value.folder;
  async function chooseFolder() {
    const picked = await open({ directory: true });
    if (typeof picked === "string") onChange({ folder: picked });
  }
  return (
    <fieldset className={styles.group}>
      <legend>{label}</legend>
      <span className={styles.value}>{folder ?? strings.nextToOriginal}</span>
      <span className={styles.row}>
        <button type="button" onClick={() => void chooseFolder()}>
          {strings.chooseFolder}
        </button>
        {folder !== null && (
          <button type="button" onClick={() => onChange("nextToOriginal")}>
            {strings.saveNextToOriginal}
          </button>
        )}
      </span>
    </fieldset>
  );
}

type ProgramFieldProps = {
  label: string;
  value: string | null;
  onChange: (value: string | null) => void;
};
function ProgramField({ label, value, onChange }: ProgramFieldProps) {
  async function chooseProgram() {
    const picked = await open({ directory: false });
    if (typeof picked === "string") onChange(picked);
  }
  return (
    <fieldset className={styles.group}>
      <legend>{label}</legend>
      <span className={styles.value}>{value ?? strings.findAutomatically}</span>
      <span className={styles.row}>
        <button type="button" onClick={() => void chooseProgram()}>
          {strings.chooseProgram}
        </button>
        {value !== null && (
          <button type="button" onClick={() => onChange(null)}>
            {strings.findAutomatically}
          </button>
        )}
      </span>
      <span className={styles.value}>{strings.appliesAfterRestart}</span>
    </fieldset>
  );
}
type FontSelectProps = {
  id: string;
  value: string | null;
  onChange: (value: string | null) => void;
};
export function FontSelect({ id, value, onChange }: FontSelectProps) {
  const [fonts, setFonts] = useState<string[]>([]);
  useEffect(() => {
    void commands.listFonts().then((result) => {
      if (result.status === "ok") setFonts(result.data);
    });
  }, []);
  const choices = value && !fonts.includes(value) ? [value, ...fonts] : fonts;
  return (
    <select
      id={id}
      value={value ?? ""}
      onChange={(event) => onChange(event.target.value || null)}
    >
      <option value="">{strings.systemDefault}</option>
      {choices.map((font) => (
        <option key={font} value={font}>
          {font}
        </option>
      ))}
    </select>
  );
}
