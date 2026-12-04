import { open } from "@tauri-apps/plugin-dialog";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, expect, test, vi } from "vitest";
import type {
  Cleaned_Serialize,
  CleanRequest_Deserialize,
  Settings_Serialize,
} from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { defaultSettings } from "../test/settings";
import { mockCommands } from "../test/tauri";
import CleanPaste from "./CleanPaste";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "innerText", {
    configurable: true,
    get() {
      return this.textContent;
    },
  });
});

beforeEach(() => {
  useStore.setState({ settings: null, error: null, screen: "cleanPaste" });
});

type Setup = {
  stored?: Partial<Settings_Serialize>;
  result?: Cleaned_Serialize | null;
  copy?: () => boolean;
  save?: () => number;
};

async function renderCleanPaste({
  stored = {},
  result = { html: "<p><strong>Hi</strong></p>", text: "Hi" },
  copy = () => true,
  save = () => 7,
}: Setup = {}) {
  const cleanInput = vi.fn(
    (_args: { request: CleanRequest_Deserialize }) => result,
  );
  const copyCleaned = vi.fn(copy);
  const saveCleanedDocx = vi.fn(save);
  const setSettings = vi.fn(() => null);
  mockCommands({
    getSettings: () => ({ ...defaultSettings, ...stored }),
    setSettings,
    listFonts: () => ["Georgia"],
    cleanInput,
    copyCleaned,
    saveCleanedDocx,
  });
  render(<CleanPaste />);
  const box = await screen.findByRole("textbox", {
    name: strings.pasteBoxLabel,
  });
  return {
    box,
    cleanInput,
    copyCleaned,
    saveCleanedDocx,
    setSettings,
    user: userEvent.setup(),
  };
}

function paste(box: HTMLElement, html: string, text: string) {
  const data: Record<string, string> = {
    "text/html": html,
    "text/plain": text,
  };
  fireEvent.paste(box, {
    clipboardData: { getData: (type: string) => data[type] ?? "" },
  });
  box.innerHTML = html;
  fireEvent.input(box);
}

function type(box: HTMLElement, text: string) {
  box.textContent = text;
  fireEvent.input(box);
}

const lastRequest = (cleanInput: ReturnType<typeof vi.fn>) =>
  cleanInput.mock.lastCall?.[0].request as CleanRequest_Deserialize;

test("pasting rich content sends its HTML and text and shows the result unchanged", async () => {
  const { box, cleanInput } = await renderCleanPaste();
  paste(box, "<p><b>Hi</b></p>", "Hi");
  const frame = await screen.findByTitle(strings.resultLabel);
  expect(frame.tagName).toBe("IFRAME");
  expect(frame).toHaveAttribute("sandbox", "");
  const srcdoc = frame.getAttribute("srcdoc") ?? "";
  expect(srcdoc).toContain("<p><strong>Hi</strong></p>");
  expect(srcdoc.startsWith("<!doctype html>")).toBe(true);
  expect(srcdoc).toContain("font:14px/1.5 system-ui");
  expect(lastRequest(cleanInput)).toEqual({
    html: "<p><b>Hi</b></p>",
    text: "Hi",
    style: "richText",
    font: null,
    fontSize: null,
  });
});

test("typed Markdown is sent as text only", async () => {
  const { box, cleanInput } = await renderCleanPaste();
  type(box, "# Title");
  await waitFor(() => expect(cleanInput).toHaveBeenCalled());
  expect(lastRequest(cleanInput)).toMatchObject({
    html: null,
    text: "# Title",
  });
});

test("a plain text paste sends no HTML", async () => {
  const { box, cleanInput } = await renderCleanPaste();
  paste(box, "", "- one\n- two");
  await waitFor(() => expect(cleanInput).toHaveBeenCalled());
  expect(lastRequest(cleanInput)).toMatchObject({
    html: null,
    text: "- one\n- two",
  });
});

test("editing pasted content sends what the box holds now, not the old HTML", async () => {
  const { box, cleanInput } = await renderCleanPaste();
  paste(box, "<p><b>Hi</b></p>", "Hi");
  await waitFor(() => expect(cleanInput).toHaveBeenCalledTimes(1));
  box.innerHTML = "<p><b>Hello</b></p>";
  fireEvent.input(box);
  await waitFor(() => expect(cleanInput).toHaveBeenCalledTimes(2));
  expect(lastRequest(cleanInput)).toMatchObject({
    html: "<p><b>Hello</b></p>",
    text: "Hello",
  });
});

test("emptying the box clears the result and disables the copy buttons", async () => {
  const { box } = await renderCleanPaste();
  type(box, "Hi");
  await screen.findByTitle(strings.resultLabel);
  type(box, "");
  expect(await screen.findByLabelText(strings.resultLabel)).toHaveValue("");
  expect(
    screen.getByRole("button", { name: strings.copyCleaned }),
  ).toBeDisabled();
  expect(
    screen.getByRole("button", { name: strings.copyPlain }),
  ).toBeDisabled();
});

test("plain text and Markdown results show as text", async () => {
  const { box } = await renderCleanPaste({
    result: { html: null, text: "# Hi" },
  });
  type(box, "Hi");
  await waitFor(() =>
    expect(screen.getByLabelText(strings.resultLabel)).toHaveValue("# Hi"),
  );
});

test("the controls start from the settings and do not change them", async () => {
  const { box, cleanInput, setSettings, user } = await renderCleanPaste({
    stored: { cleanStyle: "markdown", cleanFont: "Georgia", cleanFontSize: 12 },
  });
  expect(
    screen.getByRole("combobox", { name: strings.settingLabels.cleanStyle }),
  ).toHaveValue("markdown");
  expect(
    screen.getByRole("combobox", { name: strings.settingLabels.cleanFont }),
  ).toHaveValue("Georgia");
  expect(
    screen.getByRole("spinbutton", {
      name: strings.settingLabels.cleanFontSize,
    }),
  ).toHaveValue(12);
  type(box, "Hi");
  await waitFor(() => expect(cleanInput).toHaveBeenCalled());
  expect(lastRequest(cleanInput)).toMatchObject({
    style: "markdown",
    font: "Georgia",
    fontSize: 12,
  });
  await user.selectOptions(
    screen.getByRole("combobox", { name: strings.settingLabels.cleanStyle }),
    strings.cleanStyles.plainText,
  );
  expect(setSettings).not.toHaveBeenCalled();
});

test("changing font, size and style changes the request", async () => {
  const { box, cleanInput, user } = await renderCleanPaste();
  type(box, "Hi");
  await waitFor(() => expect(cleanInput).toHaveBeenCalled());
  await screen.findByRole("option", { name: "Georgia" });
  await user.selectOptions(
    screen.getByRole("combobox", { name: strings.settingLabels.cleanFont }),
    "Georgia",
  );
  await user.type(
    screen.getByRole("spinbutton", {
      name: strings.settingLabels.cleanFontSize,
    }),
    "14",
  );
  await user.selectOptions(
    screen.getByRole("combobox", { name: strings.settingLabels.cleanStyle }),
    strings.cleanStyles.plainText,
  );
  await waitFor(() =>
    expect(lastRequest(cleanInput)).toMatchObject({
      style: "plainText",
      font: "Georgia",
      fontSize: 14,
    }),
  );
});

test("Copy cleaned and Copy as plain text call the command and announce it", async () => {
  const { box, copyCleaned, user } = await renderCleanPaste();
  paste(box, "<p><b>Hi</b></p>", "Hi");
  const rich = screen.getByRole("button", { name: strings.copyCleaned });
  await waitFor(() => expect(rich).toBeEnabled());
  await user.click(rich);
  expect(copyCleaned).toHaveBeenLastCalledWith({
    request: expect.objectContaining({ html: "<p><b>Hi</b></p>", text: "Hi" }),
    plainOnly: false,
  });
  expect(await screen.findByRole("status")).toHaveTextContent(strings.copied);
  await user.click(screen.getByRole("button", { name: strings.copyPlain }));
  expect(copyCleaned).toHaveBeenLastCalledWith({
    request: expect.anything(),
    plainOnly: true,
  });
});

test("a failed copy is announced as a sentence", async () => {
  const message = "Mikasa could not write to the clipboard. Try again.";
  const { box, user } = await renderCleanPaste({
    copy: () => {
      throw { code: "clipboardWriteFailed", message, details: null };
    },
  });
  type(box, "Hi");
  const rich = screen.getByRole("button", { name: strings.copyCleaned });
  await waitFor(() => expect(rich).toBeEnabled());
  await user.click(rich);
  expect(await screen.findByRole("status")).toHaveTextContent(message);
});

test("nothing touches the clipboard until a copy button is pressed", async () => {
  const { box, copyCleaned, cleanInput } = await renderCleanPaste();
  type(box, "Hi");
  await waitFor(() => expect(cleanInput).toHaveBeenCalled());
  expect(copyCleaned).not.toHaveBeenCalled();
});

test("the advanced note names the hotkey and opens Settings", async () => {
  const { user } = await renderCleanPaste();
  expect(
    screen.getByText(strings.advancedNote("Ctrl+Shift+V"), {
      exact: false,
    }),
  ).toBeVisible();
  await user.click(screen.getByRole("button", { name: strings.openSettings }));
  expect(useStore.getState().screen).toBe("settings");
});

test("the advanced note mentions the tray item when the hotkey is off", async () => {
  await renderCleanPaste({ stored: { cleanHotkey: null } });
  expect(
    screen.getByText(strings.advancedNote(null), { exact: false }),
  ).toBeVisible();
});

test("the box, result and controls are reachable by keyboard in order", async () => {
  const { box, user } = await renderCleanPaste();
  type(box, "Hi");
  await screen.findByTitle(strings.resultLabel);
  await user.tab();
  expect(box).toHaveFocus();
  for (const name of [
    strings.settingLabels.cleanFont,
    strings.settingLabels.cleanFontSize,
    strings.settingLabels.cleanStyle,
  ]) {
    await user.tab();
    expect(screen.getByLabelText(name)).toHaveFocus();
  }
});

test("Save as Word asks for a folder once, then sends the request and the folder", async () => {
  vi.mocked(open).mockResolvedValue("/Users/me/Documents");
  const { box, saveCleanedDocx, user } = await renderCleanPaste();
  paste(box, "<p><b>Hi</b></p>", "Hi");
  const save = screen.getByRole("button", { name: strings.saveAsWord });
  await waitFor(() => expect(save).toBeEnabled());
  await user.click(save);
  expect(open).toHaveBeenCalledWith({ directory: true });
  expect(saveCleanedDocx).toHaveBeenCalledWith({
    request: expect.objectContaining({ html: "<p><b>Hi</b></p>", text: "Hi" }),
    outputFolder: "/Users/me/Documents",
  });
  expect(await screen.findByRole("status")).toHaveTextContent(
    strings.savingWord,
  );
});

test("Save as Word uses the saved output folder without asking", async () => {
  vi.mocked(open).mockClear();
  const { box, saveCleanedDocx, user } = await renderCleanPaste({
    stored: { outputLocation: { folder: "/outputs" } },
  });
  type(box, "Hi");
  const save = screen.getByRole("button", { name: strings.saveAsWord });
  await waitFor(() => expect(save).toBeEnabled());
  await user.click(save);
  expect(open).not.toHaveBeenCalled();
  expect(saveCleanedDocx).toHaveBeenCalledWith({
    request: expect.anything(),
    outputFolder: "/outputs",
  });
});

test("a cancelled folder dialog saves nothing", async () => {
  vi.mocked(open).mockResolvedValue(null);
  const { box, saveCleanedDocx, user } = await renderCleanPaste();
  type(box, "Hi");
  const save = screen.getByRole("button", { name: strings.saveAsWord });
  await waitFor(() => expect(save).toBeEnabled());
  await user.click(save);
  expect(saveCleanedDocx).not.toHaveBeenCalled();
});

test("a failed Word export is announced as a sentence", async () => {
  vi.mocked(open).mockResolvedValue("/out");
  const message =
    "This needs pandoc, which is not installed. Reinstall Mikasa.";
  const { box, user } = await renderCleanPaste({
    save: () => {
      throw { code: "engineMissing", message, details: null };
    },
  });
  type(box, "Hi");
  const save = screen.getByRole("button", { name: strings.saveAsWord });
  await waitFor(() => expect(save).toBeEnabled());
  await user.click(save);
  expect(await screen.findByRole("status")).toHaveTextContent(message);
});
