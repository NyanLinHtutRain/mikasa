import type { Settings_Serialize as Settings } from "../../bindings";
import { strings } from "../../strings";

type KeyOf<T> = {
  [K in keyof Settings]-?: Settings[K] extends T ? K : never;
}[keyof Settings];

export type FieldSpec =
  | { kind: "toggle"; key: KeyOf<boolean> }
  | {
      kind: "number";
      key: "imageQuality" | "cleanFontSize";
      min: number;
      max?: number;
      integer?: boolean;
      optional?: boolean;
    }
  | { kind: "select"; key: "cleanStyle" }
  | { kind: "folder"; key: "outputLocation" }
  | { kind: "font"; key: "cleanFont" }
  | { kind: "hotkey"; key: "cleanHotkey" }
  | { kind: "concurrency"; key: "concurrency" }
  | { kind: "program"; key: "libreOfficePath" };

export type FieldGroup = { title: string; fields: FieldSpec[] };

export const cleanPasteFields: FieldSpec[] = [
  { kind: "select", key: "cleanStyle" },
  { kind: "font", key: "cleanFont" },
  { kind: "number", key: "cleanFontSize", min: 1, optional: true },
  { kind: "hotkey", key: "cleanHotkey" },
];

export const settingGroups: FieldGroup[] = [
  {
    title: strings.settingGroups.output,
    fields: [
      { kind: "folder", key: "outputLocation" },
      { kind: "toggle", key: "keepMetadata" },
    ],
  },
  {
    title: strings.settingGroups.images,
    fields: [
      { kind: "number", key: "imageQuality", min: 1, max: 100, integer: true },
    ],
  },
  {
    title: strings.settingGroups.jobs,
    fields: [
      { kind: "concurrency", key: "concurrency" },
      { kind: "program", key: "libreOfficePath" },
    ],
  },
  {
    title: strings.settingGroups.cleanPaste,
    fields: cleanPasteFields,
  },
  {
    title: strings.settingGroups.app,
    fields: [
      { kind: "toggle", key: "launchAtLogin" },
      { kind: "toggle", key: "updateCheck" },
    ],
  },
];
