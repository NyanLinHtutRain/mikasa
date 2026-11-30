import type { StateCreator } from "zustand";
import { commands, type Settings_Serialize as Settings } from "../bindings";
import type { Store } from "./store";

export type SettingKey = keyof Settings;
export type SettingsSlice = {
  settings: Settings | null;
  loadSettings: () => Promise<void>;
  updateSetting: <K extends SettingKey>(key: K, value: Settings[K]) => void;
};

// Saves run one after another so the last change always wins on disk.
let saving = Promise.resolve();

export const createSettingsSlice: StateCreator<Store, [], [], SettingsSlice> = (
  set,
  get,
) => ({
  settings: null,
  loadSettings: async () => set({ settings: await commands.getSettings() }),
  updateSetting: (key, value) => {
    const current = get().settings;
    if (!current) return;
    const next = { ...current, [key]: value };
    set({ settings: next });
    saving = saving.then(async () => {
      const result = await commands.setSettings(next);
      if (result.status === "error") {
        get().showError(result.error.message);
        await get().loadSettings();
      }
    });
  },
});
