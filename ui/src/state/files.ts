import { open } from "@tauri-apps/plugin-dialog";
import type { StateCreator } from "zustand";
import { commands, type FileInfo_Serialize } from "../bindings";
import type { Store } from "./store";

export type PickerFilter = { name: string; extensions: string[] };

export type FilesSlice = {
  files: FileInfo_Serialize[];
  addFiles: (files: FileInfo_Serialize[]) => void;
  addPaths: (paths: string[]) => Promise<void>;
  pickFiles: (filter?: PickerFilter) => Promise<void>;
  removeFile: (path: string) => void;
  clearFiles: () => void;
};

export const createFilesSlice: StateCreator<Store, [], [], FilesSlice> = (
  set,
  get,
) => ({
  files: [],
  addFiles: (added) =>
    set(({ files }) => {
      const paths = new Set(files.map((file) => file.path));
      const next = [...files];
      for (const file of added) {
        if (!paths.has(file.path)) {
          paths.add(file.path);
          next.push(file);
        }
      }
      return { files: next };
    }),
  addPaths: async (paths) => {
    const result = await commands.inspectFiles(paths);
    if (result.status === "error") {
      get().showError(result.error.message);
      return;
    }
    get().addFiles(result.data);
    get().navigate("files");
  },
  pickFiles: async (filter) => {
    const paths = await open({
      multiple: true,
      filters: filter ? [filter] : undefined,
    });
    if (paths?.length) {
      await get().addPaths(paths);
    }
  },
  removeFile: (path) =>
    set(({ files }) => ({ files: files.filter((file) => file.path !== path) })),
  clearFiles: () => set({ files: [] }),
});
