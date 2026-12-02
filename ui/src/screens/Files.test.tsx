import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { ActionDescriptor, ListedOperation_Serialize } from "../bindings";
import EditorStub from "../components/EditorStub";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { engines, listed, operations } from "../test/descriptors";
import { fileInfo, inspectPaths } from "../test/files";
import { mockCommands } from "../test/tauri";
import Files from "./Files";

const first = fileInfo("/files/first.txt");
const unknown = { ...fileInfo("/files/unknown.bin"), reason: "Not supported." };
beforeEach(() => {
  useStore.setState({
    files: [first, unknown],
    screen: "files",
    editing: null,
  });
});
const actions: ActionDescriptor[] = [
  { id: "copy", label: "Copy", icon: "Copy" },
  { id: "move", label: "Move", icon: "FolderInput" },
];
function mockBackend(
  listedOperations: ListedOperation_Serialize[],
  movedTo: string[] = [],
) {
  const listOperations = vi.fn(() => listedOperations);
  const startJob = vi.fn(() => [1]);
  const runAction = vi.fn(() => movedTo);
  mockCommands({
    listOperations,
    startJob,
    engineAvailability: () => engines,
    listActions: () => actions,
    runAction,
    inspectFiles: inspectPaths,
  });
  return { listOperations, startJob, runAction };
}
test("lists files with unsupported reasons and removes them", async () => {
  const { listOperations } = mockBackend([]);
  render(<Files />);
  expect(screen.getByText("first.txt")).toBeVisible();
  expect(screen.getByText("Not supported.")).toBeVisible();
  await userEvent.click(
    screen.getByRole("button", { name: strings.remove("unknown.bin") }),
  );
  expect(screen.queryByText("unknown.bin")).not.toBeInTheDocument();
  await waitFor(() =>
    expect(listOperations).toHaveBeenLastCalledWith({ files: [first] }),
  );
});
test("groups come from the backend and empty groups are hidden", async () => {
  mockBackend([listed(operations.compress)]);
  render(<Files />);
  expect(await screen.findByRole("button", { name: "Compress" })).toBeVisible();
  expect(screen.getByRole("heading", { name: strings.tools })).toBeVisible();
  expect(
    screen.queryByRole("heading", { name: strings.convertTo }),
  ).not.toBeInTheDocument();
});
test("keyboard only: pick a tile, change an option and start", async () => {
  const user = userEvent.setup();
  const { startJob } = mockBackend([
    listed(operations.toSomething),
    listed(operations.compress),
    listed(operations.crop),
  ]);
  render(<Files />);
  await screen.findByRole("button", { name: "Compress" });
  await user.tab();
  await user.tab();
  await user.tab();
  expect(screen.getByRole("button", { name: "Something" })).toHaveFocus();
  await user.tab();
  await user.keyboard("{ArrowRight}{ArrowLeft}{Enter}");
  expect(screen.getByLabelText("Mode")).toHaveFocus();
  await user.tab();
  await user.tab();
  expect(screen.getByRole("switch", { name: "Keep metadata" })).toHaveFocus();
  await user.keyboard(" ");
  await user.tab();
  expect(screen.getByRole("button", { name: strings.start })).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(startJob).toHaveBeenCalledWith({
    operationId: "compress",
    paths: [first.path, unknown.path],
    options: {
      mode: { kind: "text", value: "preset" },
      quality: { kind: "number", value: 85 },
      keepMetadata: { kind: "bool", value: false },
    },
    outputFolder: null,
  });
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Compress" })).toHaveFocus(),
  );
  expect(screen.queryByRole("form")).not.toBeInTheDocument();
});
test("an operation without options starts at once", async () => {
  const { startJob } = mockBackend([listed(operations.toSomething)]);
  render(<Files />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Something" }),
  );
  expect(startJob).toHaveBeenCalledWith({
    operationId: operations.toSomething.id,
    paths: [first.path, unknown.path],
    options: {},
    outputFolder: null,
  });
  expect(screen.queryByRole("form")).not.toBeInTheDocument();
});
test("an operation missing an engine shows the install note", async () => {
  const { startJob } = mockBackend([
    listed(operations.office, ["libreOffice"]),
  ]);
  render(<Files />);
  await userEvent.click(await screen.findByRole("button", { name: "Office" }));
  expect(
    await screen.findByText(strings.installEngine("LibreOffice")),
  ).toBeVisible();
  expect(startJob).not.toHaveBeenCalled();
});
test("a pill missing an engine still opens the panel with the install note", async () => {
  const { startJob } = mockBackend([
    listed(operations.toOffice, ["libreOffice"]),
  ]);
  render(<Files />);
  await userEvent.click(await screen.findByRole("button", { name: "Docx" }));
  expect(
    await screen.findByText(strings.installEngine("LibreOffice")),
  ).toBeVisible();
  expect(startJob).not.toHaveBeenCalled();
});
test("an editor operation opens the editor stub and Escape returns", async () => {
  mockBackend([listed(operations.crop)]);
  render(<Files />);
  await userEvent.click(await screen.findByRole("button", { name: "Crop" }));
  expect(useStore.getState().screen).toBe("editor");
  expect(useStore.getState().editing).toEqual(operations.crop);
  render(<EditorStub />);
  expect(screen.getByRole("heading", { name: "Crop" })).toBeVisible();
  await userEvent.keyboard("{Escape}");
  expect(useStore.getState().screen).toBe("files");
});
test("actions show for unsupported files and run on the whole selection", async () => {
  const { runAction } = mockBackend([]);
  render(<Files />);
  const copy = await screen.findByRole("button", { name: "Copy" });
  expect(screen.getByRole("heading", { name: strings.actions })).toBeVisible();
  await userEvent.click(copy);
  expect(runAction).toHaveBeenCalledWith({
    action: "copy",
    paths: [first.path, unknown.path],
  });
  expect(useStore.getState().files).toEqual([first, unknown]);
});
test("a move replaces the files with their new locations", async () => {
  const movedTo = ["/archive/first.txt", "/archive/unknown.bin"];
  mockBackend([], movedTo);
  render(<Files />);
  await userEvent.click(await screen.findByRole("button", { name: "Move" }));
  await waitFor(() =>
    expect(useStore.getState().files.map((file) => file.path)).toEqual(movedTo),
  );
});
test("a failed action shows its message", async () => {
  mockCommands({
    listOperations: () => [],
    engineAvailability: () => engines,
    listActions: () => actions,
    runAction: () => {
      throw { code: "nameTaken", message: "Name taken.", details: null };
    },
  });
  render(<Files />);
  await userEvent.click(await screen.findByRole("button", { name: "Move" }));
  await waitFor(() => expect(useStore.getState().error).toBe("Name taken."));
});
