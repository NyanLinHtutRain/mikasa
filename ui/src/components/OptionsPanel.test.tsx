import { openUrl } from "@tauri-apps/plugin-opener";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { ListedOperation_Serialize } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { engines, listed, operations } from "../test/descriptors";
import { fileInfo } from "../test/files";
import { mockCommands } from "../test/tauri";
import OptionsPanel from "./OptionsPanel";

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn(async () => {}),
}));

const files = [fileInfo("/files/first.txt")];
beforeEach(() => {
  useStore.setState({ files, engines });
});
function renderPanel(operation: ListedOperation_Serialize, onClose = vi.fn()) {
  render(<OptionsPanel listed={operation} onClose={onClose} />);
  return onClose;
}
test("fields appear only while their visibleIf condition holds", async () => {
  renderPanel(listed(operations.compress));
  expect(screen.getByLabelText("Quality")).toBeVisible();
  expect(screen.queryByLabelText("Target size")).not.toBeInTheDocument();
  await userEvent.selectOptions(screen.getByLabelText("Mode"), "target");
  expect(screen.queryByLabelText("Quality")).not.toBeInTheDocument();
  expect(screen.getByLabelText("Target size")).toBeVisible();
});
test("Start sends the defaults of the visible fields and closes", async () => {
  const startJob = vi.fn(() => [1]);
  mockCommands({ startJob });
  const onClose = renderPanel(listed(operations.compress));
  expect(screen.getByLabelText("Mode")).toHaveFocus();
  await userEvent.click(screen.getByRole("button", { name: strings.start }));
  expect(startJob).toHaveBeenCalledWith({
    operationId: "compress",
    paths: ["/files/first.txt"],
    options: {
      mode: { kind: "text", value: "preset" },
      quality: { kind: "number", value: 85 },
      keepMetadata: { kind: "bool", value: true },
    },
    outputFolder: null,
  });
  expect(onClose).toHaveBeenCalled();
});
test("a failed start shows the backend message under the button", async () => {
  mockCommands({
    startJob: () => {
      throw {
        code: "invalidOptions",
        message: "Quality is wrong.",
        details: null,
      };
    },
  });
  const onClose = renderPanel(listed(operations.compress));
  await userEvent.click(screen.getByRole("button", { name: strings.start }));
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Quality is wrong.",
  );
  expect(onClose).not.toHaveBeenCalled();
});
test("a missing engine shows the install note and link instead of Start", async () => {
  renderPanel(listed(operations.office, ["libreOffice"]));
  expect(screen.getByText(strings.installEngine("LibreOffice"))).toBeVisible();
  expect(
    screen.queryByRole("button", { name: strings.start }),
  ).not.toBeInTheDocument();
  await userEvent.click(
    screen.getByRole("button", { name: strings.getEngine("LibreOffice") }),
  );
  expect(openUrl).toHaveBeenCalledWith("https://www.libreoffice.org/download/");
});
test("Escape closes the panel", async () => {
  const onClose = renderPanel(listed(operations.compress));
  await userEvent.keyboard("{Escape}");
  expect(onClose).toHaveBeenCalled();
});
