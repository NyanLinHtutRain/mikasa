import { open } from "@tauri-apps/plugin-dialog";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { PasteSupport, Settings_Serialize } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { defaultSettings } from "../test/settings";
import { mockCommands } from "../test/tauri";
import Settings from "./Settings";
import { settingGroups } from "./settings/fields";

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(async () => "/outputs"),
}));
const labels = strings.settingLabels;

beforeEach(() => {
  useStore.setState({ settings: null, error: null });
});
async function renderSettings(
  stored: Partial<Settings_Serialize> = {},
  support: PasteSupport = "ready",
) {
  const current = { ...defaultSettings, ...stored };
  const setSettings = vi.fn(() => null);
  mockCommands({
    getSettings: () => current,
    setSettings,
    listFonts: () => ["Georgia", "Inter"],
    pasteSupport: () => support,
  });
  render(<Settings />);
  await screen.findByRole("heading", { name: strings.settingGroups.app });
  const saved = (change: Partial<Settings_Serialize>) =>
    waitFor(() =>
      expect(setSettings).toHaveBeenLastCalledWith({
        settings: { ...current, ...change },
      }),
    );
  return { setSettings, saved, user: userEvent.setup() };
}

test("every setting has a field", () => {
  const keys = settingGroups.flatMap((group) => group.fields.map((f) => f.key));
  expect(keys.sort()).toEqual(Object.keys(defaultSettings).sort());
});
test.each([
  ["keepMetadata", true],
  ["launchAtLogin", false],
  ["updateCheck", false],
] as const)("the %s toggle saves its new state", async (key, initial) => {
  const { saved, user } = await renderSettings();
  const toggle = screen.getByRole("switch", { name: labels[key] });
  expect(toggle).toHaveProperty("checked", initial);
  await user.click(toggle);
  await saved({ [key]: !initial });
});
test("image quality saves only values from 1 to 100", async () => {
  const { setSettings, saved } = await renderSettings();
  const input = screen.getByRole("spinbutton", { name: labels.imageQuality });
  expect(input).toHaveValue(85);
  fireEvent.change(input, { target: { value: "70" } });
  await saved({ imageQuality: 70 });
  fireEvent.change(input, { target: { value: "" } });
  fireEvent.change(input, { target: { value: "150" } });
  expect(input).toHaveValue(150);
  expect(setSettings).toHaveBeenCalledTimes(1);
  fireEvent.blur(input);
  expect(input).toHaveValue(70);
});
test("an empty font size saves no size", async () => {
  const { saved } = await renderSettings({ cleanFontSize: 12 });
  const input = screen.getByRole("spinbutton", { name: labels.cleanFontSize });
  expect(input).toHaveValue(12);
  fireEvent.change(input, { target: { value: "" } });
  await saved({ cleanFontSize: null });
});
test("the Clean Paste style select saves the chosen style", async () => {
  const { saved, user } = await renderSettings();
  const select = screen.getByRole("combobox", { name: labels.cleanStyle });
  expect(select).toHaveValue("richText");
  await user.selectOptions(select, strings.cleanStyles.markdown);
  await saved({ cleanStyle: "markdown" });
});
test("the output location uses a picked folder or the original folder", async () => {
  const { saved, user } = await renderSettings();
  expect(screen.getByText(strings.nextToOriginal)).toBeVisible();
  await user.click(screen.getByRole("button", { name: strings.chooseFolder }));
  expect(open).toHaveBeenCalledWith({ directory: true });
  await saved({ outputLocation: { folder: "/outputs" } });
  expect(screen.getByText("/outputs")).toBeVisible();
  await user.click(
    screen.getByRole("button", { name: strings.saveNextToOriginal }),
  );
  await saved({ outputLocation: "nextToOriginal" });
});
test("the LibreOffice location saves a chosen program or clears it", async () => {
  const { saved, user } = await renderSettings();
  vi.mocked(open).mockResolvedValueOnce("/opt/libreoffice/program/soffice");
  expect(screen.getByText(strings.findAutomatically)).toBeVisible();
  await user.click(screen.getByRole("button", { name: strings.chooseProgram }));
  expect(open).toHaveBeenLastCalledWith({ directory: false });
  await saved({ libreOfficePath: "/opt/libreoffice/program/soffice" });
  await user.click(
    screen.getByRole("button", { name: strings.findAutomatically }),
  );
  await saved({ libreOfficePath: null });
});
test("the font select lists installed fonts after the system default", async () => {
  const { saved, user } = await renderSettings({ cleanFont: "Missing Font" });
  const select = screen.getByRole("combobox", { name: labels.cleanFont });
  await screen.findByRole("option", { name: "Inter" });
  expect(
    screen.getAllByRole("option").map((option) => option.textContent),
  ).toEqual(expect.arrayContaining([strings.systemDefault, "Missing Font"]));
  expect(select).toHaveValue("Missing Font");
  await user.selectOptions(select, "Georgia");
  await saved({ cleanFont: "Georgia" });
  await user.selectOptions(select, strings.systemDefault);
  await saved({ cleanFont: null });
});
test("the hotkey records a key combination and can be turned off", async () => {
  const { saved, user } = await renderSettings({ cleanHotkey: null });
  const recorder = screen.getByRole("button", { name: /Hotkey/ });
  expect(recorder).toHaveTextContent(strings.hotkeyOff);
  await user.click(recorder);
  await user.keyboard("{Control>}{Alt>}[KeyP]{/Alt}{/Control}");
  await saved({ cleanHotkey: "CommandOrControl+Alt+P" });
  await user.click(screen.getByRole("button", { name: strings.turnOffHotkey }));
  await saved({ cleanHotkey: null });
});
test("the desktop shortcut note shows only where the hotkey cannot paste", async () => {
  await renderSettings({}, "unavailable");
  expect(
    await screen.findByText(strings.cleanClipboardCommand),
  ).toBeInTheDocument();
});

test("concurrency is automatic until the switch is turned off", async () => {
  const { saved, user } = await renderSettings();
  const auto = screen.getByRole("switch", { name: strings.automatic });
  expect(auto).toBeChecked();
  expect(
    screen.queryByRole("spinbutton", { name: labels.concurrency }),
  ).not.toBeInTheDocument();
  await user.click(auto);
  await saved({ concurrency: 2 });
  const count = screen.getByRole("spinbutton", { name: labels.concurrency });
  fireEvent.change(count, { target: { value: "4" } });
  await saved({ concurrency: 4 });
  await user.click(auto);
  await saved({ concurrency: null });
});
test("a failed save shows the error and the stored value again", async () => {
  const message = "Mikasa could not change launch at login.";
  mockCommands({
    getSettings: () => defaultSettings,
    setSettings: () => {
      throw { code: "launchAtLoginFailed", message, details: null };
    },
    listFonts: () => [],
    pasteSupport: () => "ready",
  });
  render(<Settings />);
  const user = userEvent.setup();
  const toggle = await screen.findByRole("switch", {
    name: labels.launchAtLogin,
  });
  await user.click(toggle);
  await waitFor(() => expect(useStore.getState().error).toBe(message));
  expect(toggle).not.toBeChecked();
});
