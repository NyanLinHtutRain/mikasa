import { openUrl } from "@tauri-apps/plugin-opener";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { mockCommands } from "../test/tauri";
import About from "./About";

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn(async () => {}),
}));
const notices = [
  "# Third-party software",
  "",
  "## tool 1.0",
  "- License: MIT",
  "",
  "## Fraunces (font)",
  "- License: OFL-1.1",
  "- Copyright: Copyright 2020 The Fraunces Project Authors",
  "",
  "## Figtree (font)",
  "- License: OFL-1.1",
  "- Copyright: Copyright 2022 The Figtree Project Authors",
  "",
].join("\n");
const repository = "https://github.com/NyanLinHtutRain/mikasa";

function renderAbout() {
  mockCommands({
    aboutInfo: () => ({ version: "1.2.3", repository, notices }),
  });
  render(<About />);
  return userEvent.setup();
}

test("shows the version and the generated notices unchanged", async () => {
  renderAbout();
  expect(await screen.findByText(strings.version("1.2.3"))).toBeVisible();
  const region = screen.getByRole("region", {
    name: strings.thirdPartyNotices,
  });
  expect(region.querySelector("pre")?.textContent).toBe(notices);
  expect(region).toHaveTextContent("Fraunces (font)");
  expect(region).toHaveTextContent("Figtree (font)");
});

test("the license and project links open in the browser", async () => {
  const user = renderAbout();
  await user.click(
    await screen.findByRole("button", { name: strings.license }),
  );
  expect(openUrl).toHaveBeenLastCalledWith(
    "https://www.gnu.org/licenses/gpl-3.0.html",
  );
  await user.click(screen.getByRole("button", { name: strings.projectPage }));
  expect(openUrl).toHaveBeenLastCalledWith(repository);
});

test("a link that cannot open shows an error", async () => {
  vi.mocked(openUrl).mockRejectedValueOnce(new Error("denied"));
  const user = renderAbout();
  await user.click(
    await screen.findByRole("button", { name: strings.license }),
  );
  await waitFor(() =>
    expect(useStore.getState().error).toBe(strings.linkFailed),
  );
});
