import { open } from "@tauri-apps/plugin-dialog";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import type { CategoryInfo } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { families, inspectPaths } from "../test/files";
import { mockCommands } from "../test/tauri";
import Home from "./Home";

const picked = ["/files/one", "/files/two"];

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(async () => picked),
}));

function cardName(category: CategoryInfo) {
  return `${category.label}. ${category.description}`;
}

test("a category card opens a picker filtered by the backend extensions", async () => {
  const user = userEvent.setup();
  const inspectFiles = vi.fn(inspectPaths);
  mockCommands({ listFamilies: () => families, inspectFiles });
  render(<Home />);

  await user.click(
    await screen.findByRole("button", { name: cardName(families[0]) }),
  );

  expect(open).toHaveBeenCalledWith({
    multiple: true,
    filters: [{ name: "Images", extensions: families[0].extensions }],
  });
  await waitFor(() => expect(useStore.getState().screen).toBe("files"));
  expect(inspectFiles).toHaveBeenCalledWith({ paths: picked });
  expect(useStore.getState().files.map((file) => file.path)).toEqual(picked);
});

test("the Office files card accepts documents, slides and spreadsheets", async () => {
  const user = userEvent.setup();
  mockCommands({ listFamilies: () => families, inspectFiles: inspectPaths });
  render(<Home />);

  await user.click(
    await screen.findByRole("button", { name: /^Office files\./ }),
  );

  expect(open).toHaveBeenLastCalledWith({
    multiple: true,
    filters: [{ name: "Office files", extensions: ["docx", "pptx", "xlsx"] }],
  });
  expect(screen.queryByText("Documents")).toBeNull();
  expect(screen.queryByText("Slides")).toBeNull();
});

test("each card shows its title and description and is named with both", async () => {
  mockCommands({ listFamilies: () => families });
  render(<Home />);

  for (const category of families) {
    const card = await screen.findByRole("button", {
      name: cardName(category),
    });
    expect(card).toHaveTextContent(category.label);
    expect(card).toHaveTextContent(category.description);
  }
});

test("category names and descriptions come from the backend", async () => {
  const invented: CategoryInfo[] = [
    {
      id: "image",
      label: "Zorblax",
      icon: "Image",
      description: "Turns things into other things",
      extensions: ["zz"],
    },
  ];
  mockCommands({ listFamilies: () => invented });
  render(<Home />);

  expect(
    await screen.findByRole("button", {
      name: "Zorblax. Turns things into other things",
    }),
  ).toBeVisible();
  expect(screen.queryByText("Images")).toBeNull();
});

test("arrow keys move focus between category cards", async () => {
  const user = userEvent.setup();
  mockCommands({ listFamilies: () => families });
  render(<Home />);
  const [first, second, last] = await Promise.all(
    families.map((category) =>
      screen.findByRole("button", { name: cardName(category) }),
    ),
  );

  expect(first).toHaveAttribute("tabindex", "0");
  expect(second).toHaveAttribute("tabindex", "-1");

  first.focus();
  await user.keyboard("{ArrowRight}");
  expect(second).toHaveFocus();
  await user.keyboard("{End}");
  expect(last).toHaveFocus();
  await user.keyboard("{Home}");
  expect(first).toHaveFocus();
});

test("the featured Clean Paste card opens its screen", async () => {
  const user = userEvent.setup();
  mockCommands({ listFamilies: () => families });
  render(<Home />);

  await user.click(
    screen.getByRole("button", {
      name: `${strings.cleanPaste}. ${strings.cleanPasteSummary}`,
    }),
  );

  expect(useStore.getState().screen).toBe("cleanPaste");
});

test("the drop area opens the picker without a filter", async () => {
  const user = userEvent.setup();
  mockCommands({ listFamilies: () => families, inspectFiles: inspectPaths });
  render(<Home />);

  await user.click(screen.getByRole("button", { name: /Drop files here/ }));

  expect(open).toHaveBeenLastCalledWith({ multiple: true });
});
