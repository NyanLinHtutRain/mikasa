import { open } from "@tauri-apps/plugin-dialog";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { families, inspectPaths } from "../test/files";
import { mockCommands } from "../test/tauri";
import Home from "./Home";

const picked = ["/files/one.png", "/files/two.jpg"];

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(async () => picked),
}));

test("a family tile opens a picker filtered by the backend extensions", async () => {
  const user = userEvent.setup();
  const inspectFiles = vi.fn(inspectPaths);
  mockCommands({ listFamilies: () => families, inspectFiles });
  render(<Home />);

  await user.click(await screen.findByRole("button", { name: "Images" }));

  expect(open).toHaveBeenCalledWith({
    multiple: true,
    filters: [{ name: "Images", extensions: families[0].extensions }],
  });
  await waitFor(() => expect(useStore.getState().screen).toBe("files"));
  expect(inspectFiles).toHaveBeenCalledWith({ paths: picked });
  expect(useStore.getState().files.map((file) => file.path)).toEqual(picked);
});

test("the Clean Paste tile opens its screen", async () => {
  const user = userEvent.setup();
  mockCommands({ listFamilies: () => families });
  render(<Home />);

  expect(await screen.findByRole("button", { name: "Audio" })).toBeVisible();
  await user.click(screen.getByRole("button", { name: strings.cleanPaste }));

  expect(useStore.getState().screen).toBe("cleanPaste");
});
