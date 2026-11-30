import type { StateCreator } from "zustand";
import {
  type ActionDescriptor,
  type ActionId,
  commands,
  type EngineStatus_Serialize,
  type FileInfo_Serialize,
  type ListedOperation_Serialize,
  type OptionValues,
} from "../bindings";
import type { Store } from "./store";
export type OperationsSlice = {
  operations: ListedOperation_Serialize[];
  engines: EngineStatus_Serialize[];
  actions: ActionDescriptor[];
  loadOperations: (files: FileInfo_Serialize[]) => Promise<void>;
  startOperation: (id: string, options: OptionValues) => Promise<string | null>;
  runAction: (id: ActionId) => Promise<string | null>;
};
export const createOperationsSlice: StateCreator<
  Store,
  [],
  [],
  OperationsSlice
> = (set, get) => ({
  operations: [],
  engines: [],
  actions: [],
  loadOperations: async (files) => {
    if (files.length === 0) {
      set({ operations: [], actions: [] });
      return;
    }
    const [operations, engines, actions] = await Promise.all([
      commands.listOperations(files),
      commands.engineAvailability(),
      commands.listActions(),
    ]);
    if (get().files === files) {
      set({ operations, engines, actions });
    }
  },
  startOperation: async (id, options) => {
    const paths = get().files.map((file) => file.path);
    const result = await commands.startJob(id, paths, options, null);
    return result.status === "error" ? result.error.message : null;
  },
  runAction: async (id) => {
    const paths = get().files.map((file) => file.path);
    const result = await commands.runAction(id, paths);
    if (result.status === "error") return result.error.message;
    if (result.data.length === 0) return null;
    const moved = await commands.inspectFiles(result.data);
    if (moved.status === "error") return moved.error.message;
    set({ files: moved.data });
    return null;
  },
});
