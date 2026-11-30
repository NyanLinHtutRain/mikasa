import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import type { OptionField_Serialize, OptionValue } from "../bindings";
import { strings } from "../strings";
import { fields } from "../test/descriptors";
import { fileInfo } from "../test/files";
import OptionField from "./OptionField";

const files = [fileInfo("/files/first.txt"), fileInfo("/files/second.txt")];
function renderField(field: OptionField_Serialize, value?: OptionValue) {
  const onChange = vi.fn();
  const { container } = render(
    <OptionField
      field={field}
      value={value ?? field.default ?? undefined}
      files={files}
      onChange={onChange}
    />,
  );
  return { onChange, container };
}
test("select shows its default and reports the chosen value", async () => {
  const { onChange } = renderField(fields.mode);
  const select = screen.getByRole("combobox", { name: "Mode" });
  expect(select).toHaveValue("preset");
  await userEvent.selectOptions(select, "target");
  expect(onChange).toHaveBeenCalledWith({ kind: "text", value: "target" });
});
test("number shows its default, limits and unit, and reports changes", () => {
  const { onChange } = renderField(fields.quality);
  const input = screen.getByRole("spinbutton", { name: "Quality" });
  expect(input).toHaveValue(85);
  expect(input).toHaveAttribute("min", "1");
  expect(input).toHaveAttribute("max", "100");
  expect(screen.getByText("%")).toBeVisible();
  fireEvent.change(input, { target: { value: "70" } });
  expect(onChange).toHaveBeenLastCalledWith({ kind: "number", value: 70 });
  fireEvent.change(input, { target: { value: "" } });
  expect(onChange).toHaveBeenLastCalledWith(undefined);
});
test("toggle is a switch that reports its new state", async () => {
  const { onChange } = renderField(fields.keepMetadata);
  const toggle = screen.getByRole("switch", { name: "Keep metadata" });
  expect(toggle).toBeChecked();
  await userEvent.click(toggle);
  expect(onChange).toHaveBeenCalledWith({ kind: "bool", value: false });
});
test.each([
  [fields.title, "Report", "Notes"],
  [fields.pages, "1-end", "2-4"],
  [fields.background, "#ffffff", "#ff0000"],
])(
  "text field %# shows its default and reports text",
  (field, initial, next) => {
    const { onChange } = renderField(field);
    const input = screen.getByLabelText(field.label);
    expect(input).toHaveValue(initial);
    fireEvent.change(input, { target: { value: next } });
    expect(onChange).toHaveBeenCalledWith({ kind: "text", value: next });
  },
);
test("color and password fields use their input types", () => {
  renderField(fields.background);
  renderField(fields.password);
  expect(screen.getByLabelText("Background")).toHaveAttribute("type", "color");
  expect(screen.getByLabelText("Password")).toHaveAttribute("type", "password");
});
test("file size shows megabytes and reports bytes in the chosen unit", async () => {
  const { onChange } = renderField(fields.targetSize);
  const amount = screen.getByRole("spinbutton", { name: "Target size" });
  const unit = screen.getByRole("combobox", {
    name: strings.sizeUnit("Target size"),
  });
  expect(amount).toHaveValue(2);
  expect(unit).toHaveValue(strings.megabytes);
  fireEvent.change(amount, { target: { value: "5" } });
  expect(onChange).toHaveBeenLastCalledWith({
    kind: "bytes",
    value: 5 * 1024 * 1024,
  });
  await userEvent.selectOptions(unit, strings.kilobytes);
  expect(onChange).toHaveBeenLastCalledWith({ kind: "bytes", value: 2 * 1024 });
});
test("order lists the files and moves them up and down", async () => {
  const { onChange } = renderField(fields.order, {
    kind: "order",
    value: [0, 1],
  });
  const items = screen.getAllByRole("listitem");
  expect(items.map((item) => item.textContent)).toEqual([
    "first.txt",
    "second.txt",
  ]);
  expect(
    screen.getByRole("button", { name: strings.moveUp("first.txt") }),
  ).toBeDisabled();
  await userEvent.click(
    screen.getByRole("button", { name: strings.moveDown("first.txt") }),
  );
  expect(onChange).toHaveBeenCalledWith({ kind: "order", value: [1, 0] });
});
test("edit fields are left to the editors", () => {
  const { container } = renderField(fields.region);
  expect(container).toBeEmptyDOMElement();
});
