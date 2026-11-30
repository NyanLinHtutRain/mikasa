import { PhysicalPosition } from "@tauri-apps/api/dpi";
import type { EventCallback } from "@tauri-apps/api/event";
import type { DragDropEvent } from "@tauri-apps/api/webview";
import { act, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import App from "./App";
import { strings } from "./strings";
import { families, inspectPaths } from "./test/files";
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
  mockCommands({ listFamilies: () => families, listJobs: () => [] });
  render(<App />);
  expect(screen.getByRole("heading", { name: "Mikasa" })).toBeInTheDocument();
  expect(await screen.findByRole("button", { name: "Images" })).toBeVisible();
});

test("dropping files and folders adds them and opens the Files screen", async () => {
  const inspectFiles = vi.fn(inspectPaths);
  mockCommands({
    listFamilies: () => families,
    listJobs: () => [],
    inspectFiles,
    listOperations: () => [],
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
