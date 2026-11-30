import type { StateCreator } from "zustand";
import {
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
  loadOperations: (files: FileInfo_Serialize[]) => Promise<void>;
  startOperation: (id: string, options: OptionValues) => Promise<string | null>;
};
export const createOperationsSlice: StateCreator<
  Store,
  [],
  [],
  OperationsSlice
> = (set, get) => ({
  operations: [],
  engines: [],
  loadOperations: async (files) => {
    if (files.length === 0) {
      set({ operations: [] });
      return;
    }
    const [operations, engines] = await Promise.all([
      commands.listOperations(files),
      commands.engineAvailability(),
    ]);
    if (get().files === files) {
      set({ operations, engines });
    }
  },
  startOperation: async (id, options) => {
    const paths = get().files.map((file) => file.path);
    const result = await commands.startJob(id, paths, options, null);
    return result.status === "error" ? result.error.message : null;
  },
});
