import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect } from "react";
import { beforeEach, expect, test } from "vitest";
import { events } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { job } from "../test/jobs";
import { mockCommands } from "../test/tauri";
import JobsPanel from "./JobsPanel";

beforeEach(() => {
  useStore.setState({ jobsById: {}, jobOrder: [] });
});

function WatchedPanel() {
  const watchJobs = useStore((state) => state.watchJobs);
  useEffect(() => watchJobs(), [watchJobs]);
  return <JobsPanel />;
}

test("the panel is hidden while there are no jobs", () => {
  render(<JobsPanel />);
  expect(
    screen.queryByRole("region", { name: strings.jobs }),
  ).not.toBeInTheDocument();
});

test("jobs load on start and follow job updates", async () => {
  mockCommands({ listJobs: () => [job(1, { status: "running" })] });
  render(<WatchedPanel />);
  const first = await screen.findByRole("listitem", { name: "input-1.txt" });
  expect(within(first).getByText(strings.jobStatus.running)).toBeVisible();
  await act(() => events.jobUpdate.emit(job(1, { status: "cancelled" })));
  expect(within(first).getByText(strings.jobStatus.cancelled)).toBeVisible();
  await act(() => events.jobUpdate.emit(job(2)));
  expect(
    screen
      .getAllByRole("listitem")
      .map((row) => row.getAttribute("aria-label")),
  ).toEqual(["input-1.txt", "input-2.txt"]);
});

test("Clear finished removes done, failed and cancelled jobs", async () => {
  const { updateJob } = useStore.getState();
  updateJob(job(1, { status: "running" }));
  updateJob(
    job(2, { status: "done", output: { files: [], text: null, table: null } }),
  );
  updateJob(job(3, { status: "failed" }));
  updateJob(job(4, { status: "cancelled" }));
  render(<JobsPanel />);
  await userEvent.click(
    screen.getByRole("button", { name: strings.clearFinished }),
  );
  expect(
    screen
      .getAllByRole("listitem")
      .map((row) => row.getAttribute("aria-label")),
  ).toEqual(["input-1.txt"]);
  expect(
    screen.queryByRole("button", { name: strings.clearFinished }),
  ).not.toBeInTheDocument();
});
