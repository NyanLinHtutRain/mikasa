import { create } from "zustand";
import { createFilesSlice, type FilesSlice } from "./files";
import { createUiSlice, type UiSlice } from "./ui";

export type Store = FilesSlice & UiSlice;

export const useStore = create<Store>()((...args) => ({
  ...createFilesSlice(...args),
  ...createUiSlice(...args),
}));
