import {
  mockConvertFileSrc,
  mockIPC,
  mockWindows,
} from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import type { ErrorInfo_Serialize, FloatPreview_Serialize } from "../bindings";
import { strings } from "../strings";
import Float from "./Float";

const photo: FloatPreview_Serialize = {
  path: "/photos/photo.jpg",
  name: "photo.jpg",
  isDir: false,
  image: "/cache/previews/photo-256.jpg",
  dragIcon: "/cache/previews/photo-256.jpg",
};

function mockBackend(preview: FloatPreview_Serialize | ErrorInfo_Serialize) {
  const calls = vi.fn((_cmd: string, _args: unknown) => null);
  mockWindows("float-0");
  mockConvertFileSrc("macos");
  mockIPC((cmd, args) => {
    calls(cmd, args);
    if (cmd !== "float_preview") return null;
    if ("code" in preview) throw preview;
    return preview;
  });
  return calls;
}

test("shows the thumbnail and drags the file out as a copy", async () => {
  const calls = mockBackend(photo);
  render(<Float />);
  const image = await screen.findByRole("img", { name: "photo.jpg" });
  expect(image).toHaveAttribute(
    "src",
    `asset://localhost/${encodeURIComponent(photo.image ?? "")}`,
  );
  fireEvent.dragStart(image.parentElement as HTMLElement);
  expect(calls).toHaveBeenCalledWith(
    "plugin:drag|start_drag",
    expect.objectContaining({
      item: ["/photos/photo.jpg"],
      image: photo.dragIcon,
      options: { mode: "copy" },
    }),
  );
});

test("shows a folder icon for items without a thumbnail and closes", async () => {
  const calls = mockBackend({
    ...photo,
    path: "/photos",
    name: "photos",
    isDir: true,
    image: null,
    dragIcon: "/cache/previews/float-file.png",
  });
  const { container } = render(<Float />);
  expect(
    await screen.findByRole("img", { name: "photos" }),
  ).toBeInTheDocument();
  expect(container.querySelector("img")).toBeNull();
  await userEvent.click(
    screen.getByRole("button", { name: strings.float.close }),
  );
  expect(calls).toHaveBeenCalledWith(
    "plugin:window|close",
    expect.objectContaining({ label: "float-0" }),
  );
});

test("says when the item is not available", async () => {
  const message = "Mikasa can only use files you added.";
  mockBackend({ code: "pathNotAllowed", message, details: null });
  render(<Float />);
  expect(await screen.findByRole("alert")).toHaveTextContent(message);
});
