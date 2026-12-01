import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect } from "react";
import { beforeEach, expect, test, vi } from "vitest";
import { events } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { mockCommands } from "../test/tauri";
import UpdateBanner from "./UpdateBanner";

beforeEach(() => {
  useStore.setState({
    updateVersion: null,
    installingUpdate: false,
    error: null,
  });
});
function WatchedBanner() {
  const watchUpdates = useStore((state) => state.watchUpdates);
  useEffect(() => watchUpdates(), [watchUpdates]);
  return <UpdateBanner />;
}
test("shows an update found before the window opened and installs only when asked", async () => {
  const installUpdate = vi.fn(() => new Promise<null>(() => {}));
  mockCommands({ pendingUpdate: () => ({ version: "0.2.0" }), installUpdate });
  render(<WatchedBanner />);
  expect(
    await screen.findByText(strings.updateAvailable("0.2.0")),
  ).toBeVisible();
  expect(installUpdate).not.toHaveBeenCalled();
  await userEvent.click(
    screen.getByRole("button", { name: strings.installUpdate }),
  );
  expect(installUpdate).toHaveBeenCalledOnce();
  expect(screen.getByRole("status")).toHaveTextContent(
    strings.installingUpdate("0.2.0"),
  );
});
test("an update announced later can be dismissed", async () => {
  mockCommands({ pendingUpdate: () => null });
  render(<WatchedBanner />);
  expect(screen.queryByRole("status")).not.toBeInTheDocument();
  await act(() => events.updateAvailable.emit({ version: "0.3.0" }));
  expect(screen.getByText(strings.updateAvailable("0.3.0"))).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: strings.later }));
  expect(screen.queryByRole("status")).not.toBeInTheDocument();
});
test("a failed install shows the error and offers the update again", async () => {
  const message = "Mikasa could not install the update.";
  mockCommands({
    pendingUpdate: () => ({ version: "0.2.0" }),
    installUpdate: () => {
      throw { code: "updateFailed", message, details: null };
    },
  });
  render(<WatchedBanner />);
  await userEvent.click(
    await screen.findByRole("button", { name: strings.installUpdate }),
  );
  expect(useStore.getState().error).toBe(message);
  expect(
    screen.getByRole("button", { name: strings.installUpdate }),
  ).toBeVisible();
});
