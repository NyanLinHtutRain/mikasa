import type { StateCreator } from "zustand";
import type { OperationDescriptor_Serialize } from "../bindings";
import type { Store } from "./store";
export type Screen =
  | "home"
  | "files"
  | "cleanPaste"
  | "editor"
  | "settings"
  | "about";
export type UiSlice = {
  screen: Screen;
  error: string | null;
  editing: OperationDescriptor_Serialize | null;
  navigate: (screen: Screen) => void;
  showError: (message: string) => void;
  openEditor: (descriptor: OperationDescriptor_Serialize) => void;
};
export const createUiSlice: StateCreator<Store, [], [], UiSlice> = (set) => ({
  screen: "home",
  error: null,
  editing: null,
  navigate: (screen) => set({ screen, error: null }),
  showError: (error) => set({ error }),
  openEditor: (editing) => set({ screen: "editor", editing, error: null }),
});
