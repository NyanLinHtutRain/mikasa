import type { Settings_Serialize } from "../bindings";

export const defaultSettings: Settings_Serialize = {
  outputLocation: "nextToOriginal",
  keepMetadata: true,
  imageQuality: 85,
  concurrency: null,
  cleanStyle: "richText",
  cleanFont: null,
  cleanFontSize: null,
  cleanHotkey: "CommandOrControl+Shift+V",
  launchAtLogin: false,
  updateCheck: false,
  libreOfficePath: null,
};
