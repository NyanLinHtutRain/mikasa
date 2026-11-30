import { create } from "zustand";
import { createFilesSlice, type FilesSlice } from "./files";
import { createOperationsSlice, type OperationsSlice } from "./operations";
import { createUiSlice, type UiSlice } from "./ui";
export type Store = FilesSlice & OperationsSlice & UiSlice;
export const useStore = create<Store>()((...args) => ({
  ...createFilesSlice(...args),
  ...createOperationsSlice(...args),
  ...createUiSlice(...args),
}));
