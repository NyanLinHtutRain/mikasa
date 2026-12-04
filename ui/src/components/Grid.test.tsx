import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import Grid from "./Grid";

const letters = ["a", "b", "c", "d", "e"];

beforeEach(() => {
  const computed = window.getComputedStyle.bind(window);
  vi.spyOn(window, "getComputedStyle").mockImplementation((element) => {
    const style = computed(element);
    if (element.tagName === "FIELDSET") {
      Object.defineProperty(style, "gridTemplateColumns", {
        value: "100px 100px 100px",
      });
    }
    return style;
  });
});

afterEach(() => {
  vi.restoreAllMocks();
});

function renderGrid(onActivate: (letter: string) => void = () => {}) {
  render(
    <Grid
      label="Letters"
      items={letters}
      itemKey={(letter) => letter}
      renderItem={(letter, focus) => (
        <button type="button" onClick={() => onActivate(letter)} {...focus}>
          {letter}
        </button>
      )}
    />,
  );
}

const tile = (name: string) => screen.getByRole("button", { name });

test("only one tile is in the tab order", () => {
  renderGrid();
  expect(tile("a")).toHaveAttribute("tabindex", "0");
  for (const letter of letters.slice(1)) {
    expect(tile(letter)).toHaveAttribute("tabindex", "-1");
  }
});

test("arrow, Home and End keys move focus and clamp at the ends", async () => {
  const user = userEvent.setup();
  renderGrid();
  await user.tab();
  expect(tile("a")).toHaveFocus();

  const steps: [string, string][] = [
    ["{ArrowLeft}", "a"],
    ["{ArrowRight}", "b"],
    ["{ArrowDown}", "e"],
    ["{ArrowDown}", "e"],
    ["{ArrowUp}", "b"],
    ["{End}", "e"],
    ["{ArrowRight}", "e"],
    ["{Home}", "a"],
  ];
  for (const [key, expected] of steps) {
    await user.keyboard(key);
    expect(tile(expected)).toHaveFocus();
    expect(tile(expected)).toHaveAttribute("tabindex", "0");
  }
});

test("Tab leaves the grid from the focused tile and returns to it", async () => {
  const user = userEvent.setup();
  renderGrid();
  await user.tab();
  await user.keyboard("{ArrowRight}");
  await user.tab();
  expect(document.body).toHaveFocus();
  await user.tab({ shift: true });
  expect(tile("b")).toHaveFocus();
});

test("Enter and Space activate the focused tile", async () => {
  const user = userEvent.setup();
  const onActivate = vi.fn();
  renderGrid(onActivate);
  await user.tab();
  await user.keyboard("{ArrowRight}{Enter}");
  expect(onActivate).toHaveBeenLastCalledWith("b");
  await user.keyboard("{ArrowRight} ");
  expect(onActivate).toHaveBeenLastCalledWith("c");
});

test("the categories layout is a separate grid style", () => {
  render(
    <Grid
      label="Categories"
      layout="categories"
      items={letters}
      itemKey={(letter) => letter}
      renderItem={(letter, focus) => (
        <button type="button" {...focus}>
          {letter}
        </button>
      )}
    />,
  );
  const grid = screen.getByRole("group", { name: "Categories" });
  expect(grid.className).toContain("categories");
});
