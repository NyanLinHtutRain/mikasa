import { expect, test } from "vitest";
import { commands, type Settings_Serialize } from "./bindings";
import { mockCommands } from "./test/tauri";

const settings: Settings_Serialize = {
  outputLocation: "nextToOriginal",
  keepMetadata: true,
  imageQuality: 85,
  concurrency: null,
  cleanStyle: "richText",
  cleanFont: null,
  cleanFontSize: null,
  cleanHotkey: "CommandOrControl+Shift+V",
  launchAtLogin: false,
  updateCheck: false,
  libreOfficePath: null,
};

test("typed commands reach the backend through IPC", async () => {
  mockCommands({ getSettings: () => settings });
  await expect(commands.getSettings()).resolves.toEqual(settings);
});

test("command errors arrive as typed results", async () => {
  const error = { code: "pathNotAllowed", message: "Denied.", details: null };
  mockCommands({
    openPath: () => {
      throw error;
    },
  });
  await expect(commands.openPath("/tmp/x")).resolves.toEqual({
    status: "error",
    error,
  });
});
