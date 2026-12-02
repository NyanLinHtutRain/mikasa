import { PhysicalPosition } from "@tauri-apps/api/dpi";
import type { EventCallback } from "@tauri-apps/api/event";
import type { DragDropEvent } from "@tauri-apps/api/webview";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import App from "./App";
import { events } from "./bindings";
import { useStore } from "./state/store";
import { strings } from "./strings";
import { families, inspectPaths } from "./test/files";
import { defaultSettings } from "./test/settings";
import { mockCommands } from "./test/tauri";

const webview = vi.hoisted(() => ({
  onDragDrop: null as EventCallback<DragDropEvent> | null,
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: async (handler: EventCallback<DragDropEvent>) => {
      webview.onDragDrop = handler;
      return () => {};
    },
  }),
}));

function dragDrop(payload: DragDropEvent) {
  act(() => webview.onDragDrop?.({ event: "tauri://drag", id: 1, payload }));
}

test("shows the app name and the category tiles", async () => {
  mockCommands({
    listFamilies: () => families,
    listJobs: () => [],
    takeStartupFiles: () => [],
    pendingUpdate: () => null,
  });
  render(<App />);
  expect(screen.getByRole("heading", { name: "Mikasa" })).toBeInTheDocument();
  expect(
    await screen.findByRole("button", { name: /^Images\./ }),
  ).toBeVisible();
});

test("dropping files and folders adds them and opens the Files screen", async () => {
  const inspectFiles = vi.fn(inspectPaths);
  mockCommands({
    listFamilies: () => families,
    listJobs: () => [],
    takeStartupFiles: () => [],
    pendingUpdate: () => null,
    inspectFiles,
    listOperations: () => [],
    listActions: () => [],
    engineAvailability: () => [],
  });
  render(<App />);
  await waitFor(() => expect(webview.onDragDrop).not.toBeNull());
  const paths = ["/files/report.txt", "/files/Album"];
  const position = new PhysicalPosition(0, 0);

  dragDrop({ type: "enter", paths, position });
  expect(screen.getByRole("status")).toHaveTextContent(strings.dropFiles);

  dragDrop({ type: "drop", paths, position });
  expect(await screen.findByText("report.txt")).toBeInTheDocument();
  expect(screen.getByText("Album")).toBeInTheDocument();
  expect(inspectFiles).toHaveBeenCalledWith({ paths });
  expect(screen.queryByRole("status")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: strings.home })).toBeVisible();
});

test("the Settings button opens the settings screen", async () => {
  useStore.setState({ screen: "home", files: [] });
  mockCommands({
    listFamilies: () => families,
    listJobs: () => [],
    takeStartupFiles: () => [],
    pendingUpdate: () => null,
    getSettings: () => defaultSettings,
    listFonts: () => [],
    pasteSupport: () => "ready",
  });
  render(<App />);
  await userEvent.click(screen.getByRole("button", { name: strings.settings }));
  expect(
    await screen.findByRole("heading", { name: strings.settings }),
  ).toBeVisible();
  expect(
    screen.queryByRole("button", { name: strings.settings }),
  ).not.toBeInTheDocument();
});

test("the About button opens the about screen", async () => {
  useStore.setState({ screen: "home", files: [] });
  mockCommands({
    listFamilies: () => families,
    listJobs: () => [],
    takeStartupFiles: () => [],
    pendingUpdate: () => null,
    aboutInfo: () => ({ version: "0.1.0", repository: "", notices: "" }),
  });
  render(<App />);
  await userEvent.click(screen.getByRole("button", { name: strings.about }));
  expect(
    await screen.findByRole("region", { name: strings.thirdPartyNotices }),
  ).toBeVisible();
  expect(
    screen.queryByRole("button", { name: strings.about }),
  ).not.toBeInTheDocument();
});

test("files from the command line and from another launch open the Files screen", async () => {
  useStore.setState({ screen: "home", files: [] });
  const inspectFiles = vi.fn(inspectPaths);
  mockCommands({
    listFamilies: () => families,
    listJobs: () => [],
    takeStartupFiles: () => ["/files/first.txt"],
    pendingUpdate: () => null,
    inspectFiles,
    listOperations: () => [],
    listActions: () => [],
    engineAvailability: () => [],
  });
  render(<App />);
  expect(await screen.findByText("first.txt")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: strings.home })).toBeVisible();
  await act(() => events.filesOpened.emit({ paths: ["/files/second.txt"] }));
  expect(await screen.findByText("second.txt")).toBeInTheDocument();
  expect(inspectFiles).toHaveBeenCalledWith({ paths: ["/files/second.txt"] });
});
