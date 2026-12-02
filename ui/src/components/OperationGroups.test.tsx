import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { ActionDescriptor } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { engines, listed, operations } from "../test/descriptors";
import OperationGroups from "./OperationGroups";

const actions: ActionDescriptor[] = [
  { id: "copy", label: "Copy", icon: "Copy" },
  { id: "move", label: "Move", icon: "FolderInput" },
];

beforeEach(() => {
  useStore.setState({ engines });
});

function renderGroups(onActivate: () => void = () => {}, selectedId?: string) {
  render(
    <OperationGroups
      operations={[
        listed(operations.toSomething),
        listed(operations.toOther),
        listed(operations.toOffice, ["libreOffice"]),
        listed(operations.compress),
        listed(operations.crop),
      ]}
      actions={actions}
      selectedId={selectedId}
      onActivate={onActivate}
      onAction={() => {}}
    />,
  );
}

const group = (name: string) => screen.getByRole("group", { name });

test("convert targets are pills named by their label", () => {
  renderGroups();
  const pills = within(group(strings.convertTo)).getAllByRole("button");
  expect(pills.map((pill) => pill.textContent)).toEqual([
    "Something",
    "Other",
    `Docx${strings.needsEngine("LibreOffice")}`,
  ]);
  expect(screen.getByRole("button", { name: "Other" })).toBeVisible();
});

test("a pill that needs an engine keeps its name and describes the cue", async () => {
  const onActivate = vi.fn();
  renderGroups(onActivate);
  const pill = screen.getByRole("button", { name: "Docx" });
  expect(pill).toHaveAccessibleDescription(strings.needsEngine("LibreOffice"));
  expect(pill).toBeEnabled();
  await userEvent.click(pill);
  expect(onActivate).toHaveBeenCalledOnce();
});

test("tool cards show the backend description without changing the name", () => {
  renderGroups();
  const compress = screen.getByRole("button", { name: "Compress" });
  expect(compress).toHaveAccessibleDescription("Make files smaller.");
  expect(within(group(strings.tools)).getAllByRole("button")).toHaveLength(2);
});

test("actions are one row of buttons", () => {
  renderGroups();
  const row = within(group(strings.actions)).getAllByRole("button");
  expect(row.map((button) => button.textContent)).toEqual(["Copy", "Move"]);
});

test("the open operation is marked as current", () => {
  renderGroups(() => {}, operations.compress.id);
  expect(screen.getByRole("button", { name: "Compress" })).toHaveAttribute(
    "aria-current",
    "true",
  );
  expect(screen.getByRole("button", { name: "Crop" })).not.toHaveAttribute(
    "aria-current",
  );
});

test("arrow keys move focus along pills and cards, and Enter runs", async () => {
  const user = userEvent.setup();
  const onActivate = vi.fn();
  renderGroups(onActivate);
  await user.tab();
  expect(screen.getByRole("button", { name: "Something" })).toHaveFocus();
  await user.keyboard("{ArrowRight}");
  expect(screen.getByRole("button", { name: "Other" })).toHaveFocus();
  await user.keyboard("{End}{Home}{Enter}");
  expect(onActivate).toHaveBeenLastCalledWith(
    listed(operations.toSomething),
    screen.getByRole("button", { name: "Something" }),
  );
  await user.tab();
  expect(screen.getByRole("button", { name: "Compress" })).toHaveFocus();
  await user.keyboard("{ArrowRight}");
  expect(screen.getByRole("button", { name: "Crop" })).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(onActivate).toHaveBeenLastCalledWith(
    listed(operations.crop),
    screen.getByRole("button", { name: "Crop" }),
  );
});
