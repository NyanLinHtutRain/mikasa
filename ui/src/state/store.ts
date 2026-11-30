import { create } from "zustand";
import { createFilesSlice, type FilesSlice } from "./files";
import { createJobsSlice, type JobsSlice } from "./jobs";
import { createOperationsSlice, type OperationsSlice } from "./operations";
import { createSettingsSlice, type SettingsSlice } from "./settings";
import { createUiSlice, type UiSlice } from "./ui";
export type Store = FilesSlice &
  JobsSlice &
  OperationsSlice &
  SettingsSlice &
  UiSlice;
export const useStore = create<Store>()((...args) => ({
  ...createFilesSlice(...args),
  ...createJobsSlice(...args),
  ...createOperationsSlice(...args),
  ...createSettingsSlice(...args),
  ...createUiSlice(...args),
}));
