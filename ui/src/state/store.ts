import { create } from "zustand";
import { createFilesSlice, type FilesSlice } from "./files";
import { createJobsSlice, type JobsSlice } from "./jobs";
import { createOperationsSlice, type OperationsSlice } from "./operations";
import { createSettingsSlice, type SettingsSlice } from "./settings";
import { createUiSlice, type UiSlice } from "./ui";
import { createUpdatesSlice, type UpdatesSlice } from "./updates";
export type Store = FilesSlice &
  JobsSlice &
  OperationsSlice &
  SettingsSlice &
  UiSlice &
  UpdatesSlice;
export const useStore = create<Store>()((...args) => ({
  ...createFilesSlice(...args),
  ...createJobsSlice(...args),
  ...createOperationsSlice(...args),
  ...createSettingsSlice(...args),
  ...createUiSlice(...args),
  ...createUpdatesSlice(...args),
}));
