import { mockIPC } from "@tauri-apps/api/mocks";

type Handler = (args: Record<string, unknown>) => unknown;

/** Mocks Tauri `invoke`; commands without a handler reject. */
export function mockCommands(handlers: Record<string, Handler>) {
  mockIPC((cmd, args) => {
    const handler = handlers[cmd];
    if (!handler) {
      return Promise.reject(new Error(`Unmocked command: ${cmd}`));
    }
    return handler((args ?? {}) as Record<string, unknown>);
  });
}
