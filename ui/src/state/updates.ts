import type { StateCreator } from "zustand";
import { commands, events } from "../bindings";
import type { Store } from "./store";
export type UpdatesSlice = {
  updateVersion: string | null;
  installingUpdate: boolean;
  watchUpdates: () => () => void;
  installUpdate: () => Promise<void>;
  dismissUpdate: () => void;
};
export const createUpdatesSlice: StateCreator<Store, [], [], UpdatesSlice> = (
  set,
  get,
) => ({
  updateVersion: null,
  installingUpdate: false,
  watchUpdates: () => {
    const unlisten = events.updateAvailable.listen((event) =>
      set({ updateVersion: event.payload.version }),
    );
    void commands.pendingUpdate().then((update) => {
      if (update) set({ updateVersion: update.version });
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  },
  installUpdate: async () => {
    set({ installingUpdate: true });
    const result = await commands.installUpdate();
    if (result.status === "error") {
      set({ installingUpdate: false });
      get().showError(result.error.message);
    }
  },
  dismissUpdate: () => set({ updateVersion: null }),
});
