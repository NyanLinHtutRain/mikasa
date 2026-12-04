import { afterEach, expect, test, vi } from "vitest";

async function loadHotkey(userAgent: string) {
  vi.resetModules();
  vi.stubGlobal("navigator", { userAgent });
  return import("./hotkey");
}

afterEach(() => {
  vi.unstubAllGlobals();
});

test("a Mac shows Cmd, Ctrl and Option", async () => {
  const { displayHotkey, isMac } = await loadHotkey("Mozilla/5.0 (Macintosh)");
  expect(isMac).toBe(true);
  expect(displayHotkey("CommandOrControl+Shift+V")).toBe("Cmd+Shift+V");
  expect(displayHotkey("CommandOrControl+Control+Alt+K")).toBe(
    "Cmd+Ctrl+Option+K",
  );
});

test("Windows and Linux show Ctrl and Win", async () => {
  const { displayHotkey, isMac } = await loadHotkey("Mozilla/5.0 (Windows NT)");
  expect(isMac).toBe(false);
  expect(displayHotkey("CommandOrControl+Shift+V")).toBe("Ctrl+Shift+V");
  expect(displayHotkey("Super+Alt+K")).toBe("Win+Alt+K");
});
