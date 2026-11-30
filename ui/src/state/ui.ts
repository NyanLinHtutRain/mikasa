import type { StateCreator } from "zustand";
import type { Store } from "./store";

export type Screen = "home" | "files" | "cleanPaste";

export type UiSlice = {
  screen: Screen;
  error: string | null;
  navigate: (screen: Screen) => void;
  showError: (message: string) => void;
};

export const createUiSlice: StateCreator<Store, [], [], UiSlice> = (set) => ({
  screen: "home",
  error: null,
  navigate: (screen) => set({ screen, error: null }),
  showError: (error) => set({ error }),
});
