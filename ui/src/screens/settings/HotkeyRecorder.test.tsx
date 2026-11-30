import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { strings } from "../../strings";
import HotkeyRecorder from "./HotkeyRecorder";

function renderRecorder(value: string | null) {
  const onChange = vi.fn();
  render(
    <>
      <span id="hotkey-label">Hotkey</span>
      <HotkeyRecorder
        id="hotkey"
        labelId="hotkey-label"
        value={value}
        onChange={onChange}
      />
    </>,
  );
  const recorder = screen.getByRole("button", { name: /^Hotkey/ });
  return { onChange, recorder, user: userEvent.setup() };
}

test("shows the current hotkey in its name", () => {
  const { recorder } = renderRecorder("CommandOrControl+Shift+V");
  expect(recorder).toHaveAccessibleName("Hotkey CommandOrControl+Shift+V");
});
test("records modifiers then the key and ignores presses without a modifier", async () => {
  const { onChange, recorder, user } = renderRecorder(null);
  await user.click(recorder);
  expect(recorder).toHaveTextContent(strings.pressKeys);
  await user.keyboard("[KeyV]{Shift>}{/Shift}");
  expect(onChange).not.toHaveBeenCalled();
  await user.keyboard("{Control>}{Shift>}[Digit1]{/Shift}{/Control}");
  expect(onChange).toHaveBeenCalledWith("CommandOrControl+Shift+1");
  expect(recorder).not.toHaveTextContent(strings.pressKeys);
});
test("Escape cancels recording", async () => {
  const { onChange, recorder, user } = renderRecorder("Alt+K");
  await user.click(recorder);
  await user.keyboard("{Escape}");
  expect(recorder).toHaveTextContent("Alt+K");
  await user.keyboard("{Control>}[KeyJ]{/Control}");
  expect(onChange).not.toHaveBeenCalled();
});
test("Turn off clears the hotkey", async () => {
  const { onChange, user } = renderRecorder("Alt+K");
  await user.click(screen.getByRole("button", { name: strings.turnOffHotkey }));
  expect(onChange).toHaveBeenCalledWith(null);
});
test("Turn off is disabled when there is no hotkey", () => {
  renderRecorder(null);
  expect(
    screen.getByRole("button", { name: strings.turnOffHotkey }),
  ).toBeDisabled();
});
