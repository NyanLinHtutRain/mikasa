import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type {
  Cleaned_Serialize,
  PasteSupport,
  Settings_Serialize,
} from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { defaultSettings } from "../test/settings";
import { mockCommands } from "../test/tauri";
import CleanPaste from "./CleanPaste";

const labels = strings.settingLabels;

beforeEach(() => {
  useStore.setState({ settings: null, error: null });
});

type Setup = {
  stored?: Partial<Settings_Serialize>;
  support?: PasteSupport;
  preview?: () => Cleaned_Serialize | null;
};

async function renderCleanPaste({
  stored = {},
  support = "ready",
  preview = () => null,
}: Setup = {}) {
  const current = { ...defaultSettings, ...stored };
  const setSettings = vi.fn(() => null);
  const cleanClipboard = vi.fn();
  mockCommands({
    getSettings: () => current,
    setSettings,
    listFonts: () => ["Georgia"],
    pasteSupport: () => support,
    previewClean: preview,
    cleanClipboard,
  });
  render(<CleanPaste />);
  await screen.findByRole("heading", { name: strings.howToUse });
  return { cleanClipboard, current, setSettings, user: userEvent.setup() };
}

test("the guide names the current hotkey and the tray item", async () => {
  await renderCleanPaste();
  expect(
    screen.getByText(strings.howToHotkey("CommandOrControl+Shift+V")),
  ).toBeVisible();
  expect(screen.getByText(strings.howToTray)).toBeVisible();
});

test("the guide asks for a hotkey when it is off", async () => {
  await renderCleanPaste({ stored: { cleanHotkey: null } });
  expect(screen.getByText(strings.howToNoHotkey)).toBeVisible();
});

test("shows the Clean Paste settings fields and saves changes", async () => {
  const { current, setSettings, user } = await renderCleanPaste();
  for (const label of [labels.cleanStyle, labels.cleanFont]) {
    expect(screen.getByRole("combobox", { name: label })).toBeVisible();
  }
  expect(
    screen.getByRole("spinbutton", { name: labels.cleanFontSize }),
  ).toBeVisible();
  expect(screen.getByRole("button", { name: /^Hotkey/ })).toHaveTextContent(
    "CommandOrControl+Shift+V",
  );
  expect(
    screen.queryByRole("switch", { name: labels.launchAtLogin }),
  ).not.toBeInTheDocument();
  await user.selectOptions(
    screen.getByRole("combobox", { name: labels.cleanStyle }),
    strings.cleanStyles.plainText,
  );
  await waitFor(() =>
    expect(setSettings).toHaveBeenLastCalledWith({
      settings: { ...current, cleanStyle: "plainText" },
    }),
  );
});

test.each([
  ["needsPermission", strings.accessibilityNeeded],
  ["unavailable", strings.cleanClipboardCommand],
] as const)("shows the %s notice", async (support, text) => {
  await renderCleanPaste({ support });
  expect(await screen.findByText(text)).toBeVisible();
});

test("shows no paste notice when the hotkey can paste", async () => {
  await renderCleanPaste();
  await waitFor(() =>
    expect(screen.getByRole("button", { name: /^Hotkey/ })).toBeVisible(),
  );
  expect(
    screen.queryByText(strings.accessibilityNeeded),
  ).not.toBeInTheDocument();
  expect(
    screen.queryByText(strings.cleanClipboardCommand),
  ).not.toBeInTheDocument();
});

test("Try it shows cleaned rich text in a sandboxed frame without cleaning the clipboard", async () => {
  const { cleanClipboard, user } = await renderCleanPaste({
    preview: () => ({ html: "<p><strong>Hi</strong></p>", text: "Hi" }),
  });
  await user.click(
    screen.getByRole("button", { name: strings.previewClipboard }),
  );
  const frame = await screen.findByTitle(strings.cleanedPreview);
  expect(frame.tagName).toBe("IFRAME");
  expect(frame).toHaveAttribute("sandbox", "");
  expect(frame.getAttribute("srcdoc")).toContain("<p><strong>Hi</strong></p>");
  expect(cleanClipboard).not.toHaveBeenCalled();
});

test("Try it shows plain text and Markdown as text", async () => {
  const { user } = await renderCleanPaste({
    preview: () => ({ html: null, text: "# Hi" }),
  });
  await user.click(
    screen.getByRole("button", { name: strings.previewClipboard }),
  );
  expect(await screen.findByLabelText(strings.cleanedPreview)).toHaveValue(
    "# Hi",
  );
});

test("Try it says when the clipboard has no text", async () => {
  const { user } = await renderCleanPaste();
  await user.click(
    screen.getByRole("button", { name: strings.previewClipboard }),
  );
  expect(await screen.findByRole("status")).toHaveTextContent(
    strings.nothingToPreview,
  );
});

test("Try it shows a failed preview as an error", async () => {
  const message = "Mikasa could not open the clipboard. Try again.";
  const { user } = await renderCleanPaste({
    preview: () => {
      throw { code: "clipboardUnavailable", message, details: null };
    },
  });
  await user.click(
    screen.getByRole("button", { name: strings.previewClipboard }),
  );
  await waitFor(() => expect(useStore.getState().error).toBe(message));
});
