import { open } from "@tauri-apps/plugin-dialog";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Profiler } from "react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Job_Serialize } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { job } from "../test/jobs";
import { mockCommands } from "../test/tauri";
import JobRow from "./JobRow";
import JobsPanel from "./JobsPanel";

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(async () => "/output"),
}));

beforeEach(() => {
  useStore.setState({ jobsById: {}, jobOrder: [], error: null });
});

function renderJob(shown: Job_Serialize) {
  useStore.getState().updateJob(shown);
  render(<JobRow id={shown.id} />);
}

test("a queued job shows its file, operation and a Cancel button", async () => {
  const cancelJob = vi.fn();
  mockCommands({ cancelJob });
  renderJob(job(1));
  expect(screen.getByText("input-1.txt")).toBeVisible();
  expect(screen.getByText("Compress")).toBeVisible();
  expect(screen.getByText(strings.jobStatus.queued)).toBeVisible();
  expect(screen.getByRole("progressbar")).not.toHaveAttribute("value");
  await userEvent.click(screen.getByRole("button", { name: strings.cancel }));
  expect(cancelJob).toHaveBeenCalledWith({ id: 1 });
});

test("a running job shows its progress and stage", () => {
  renderJob(job(1, { status: "running", progress: 0.4, stage: "Encoding" }));
  expect(
    screen.getByRole("progressbar", { name: strings.progress("input-1.txt") }),
  ).toHaveAttribute("value", "0.4");
  expect(screen.getByText("Encoding")).toBeVisible();
});

test("a combined job names its first file and counts the rest", () => {
  renderJob(job(1, { inputs: ["/a/first.pdf", "/a/second.pdf", "/a/third"] }));
  expect(screen.getByText(`first.pdf ${strings.moreFiles(2)}`)).toBeVisible();
});

test("a job waiting for a password sends it or cancels", async () => {
  const answerPassword = vi.fn();
  const cancelJob = vi.fn();
  mockCommands({ answerPassword, cancelJob });
  renderJob(
    job(1, {
      status: "waitingForPassword",
      passwordPrompt: "Enter the password for input-1.txt",
    }),
  );
  const input = screen.getByLabelText("Enter the password for input-1.txt");
  expect(input).toHaveAttribute("type", "password");
  expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
  await userEvent.type(input, "secret{Enter}");
  expect(answerPassword).toHaveBeenCalledWith({ id: 1, password: "secret" });
  expect(input).toHaveValue("");
  await userEvent.click(screen.getByRole("button", { name: strings.cancel }));
  expect(cancelJob).toHaveBeenCalledWith({ id: 1 });
});

test("a job waiting for an answer continues or cancels", async () => {
  const continueJob = vi.fn();
  const cancelJob = vi.fn();
  mockCommands({ continueJob, cancelJob });
  renderJob(
    job(1, {
      status: "waitingForConfirmation",
      confirmPrompt: "The output is large. Continue?",
    }),
  );
  expect(screen.getByText("The output is large. Continue?")).toBeVisible();
  expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: strings.continue }));
  expect(continueJob).toHaveBeenCalledWith({ id: 1 });
  await userEvent.click(screen.getByRole("button", { name: strings.cancel }));
  expect(cancelJob).toHaveBeenCalledWith({ id: 1 });
});

test("a done job opens and reveals each output file", async () => {
  const openPath = vi.fn(() => null);
  const revealPath = vi.fn(() => null);
  mockCommands({ openPath, revealPath });
  const output = { files: ["/files/out.pdf"], text: null, table: null };
  renderJob(job(1, { status: "done", progress: 1, output }));
  expect(screen.getByText(strings.jobStatus.done)).toBeVisible();
  expect(
    screen.queryByRole("button", { name: strings.cancel }),
  ).not.toBeInTheDocument();
  await userEvent.click(
    screen.getByRole("button", { name: strings.openFile("out.pdf") }),
  );
  expect(openPath).toHaveBeenCalledWith({ path: "/files/out.pdf" });
  await userEvent.click(
    screen.getByRole("button", { name: strings.showFileInFolder("out.pdf") }),
  );
  expect(revealPath).toHaveBeenCalledWith({ path: "/files/out.pdf" });
});

test("text and table results can be copied", async () => {
  const user = userEvent.setup();
  const output = {
    files: [],
    text: "https://example.org",
    table: [
      ["Width", "640"],
      ["Height", "480"],
    ] as [string, string][],
  };
  renderJob(job(1, { status: "done", output }));
  const [copyText, copyTable] = screen.getAllByRole("button", {
    name: strings.copy,
  });
  await user.click(copyText);
  expect(await navigator.clipboard.readText()).toBe("https://example.org");
  expect(screen.getByRole("rowheader", { name: "Width" })).toBeVisible();
  await user.click(copyTable);
  expect(await navigator.clipboard.readText()).toBe("Width\t640\nHeight\t480");
});

test("a failed job shows the message with expandable details", async () => {
  const error = {
    code: "engineFailed",
    message: "The file could not be converted.",
    details: "ffmpeg: exit code 1",
  };
  renderJob(job(1, { status: "failed", error }));
  expect(screen.getByText(error.message)).toBeVisible();
  expect(screen.getByText(error.details)).not.toBeVisible();
  await userEvent.click(screen.getByText(strings.details));
  expect(screen.getByText(error.details)).toBeVisible();
  expect(
    screen.queryByRole("button", { name: strings.chooseFolder }),
  ).not.toBeInTheDocument();
});

test("a job blocked by a read-only folder retries in a chosen folder", async () => {
  const startJob = vi.fn(() => [2]);
  mockCommands({ startJob });
  const options = { quality: { kind: "number" as const, value: 85 } };
  const error = {
    code: "folderNotWritable",
    message: "Mikasa cannot save in this folder. Choose another folder.",
    details: "/files",
  };
  useStore.getState().updateJob(job(1, { status: "failed", options, error }));
  render(<JobsPanel />);
  await userEvent.click(
    screen.getByRole("button", { name: strings.chooseFolder }),
  );
  expect(open).toHaveBeenCalledWith({ directory: true });
  expect(startJob).toHaveBeenCalledWith({
    operationId: "compress",
    paths: ["/files/input-1.txt"],
    options,
    outputFolder: "/output",
  });
  await waitFor(() =>
    expect(
      screen.queryByRole("region", { name: strings.jobs }),
    ).not.toBeInTheDocument(),
  );
});

test("a cancelled job shows its status without actions", () => {
  renderJob(job(1, { status: "cancelled" }));
  expect(screen.getByText(strings.jobStatus.cancelled)).toBeVisible();
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
  expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
});

test("updating one job does not re-render the other rows", () => {
  const { updateJob } = useStore.getState();
  updateJob(job(1, { status: "running", progress: 0.1 }));
  updateJob(job(2, { status: "running", progress: 0.1 }));
  const renders = { first: 0, second: 0 };
  render(
    <ul>
      <Profiler id="first" onRender={() => renders.first++}>
        <JobRow id={1} />
      </Profiler>
      <Profiler id="second" onRender={() => renders.second++}>
        <JobRow id={2} />
      </Profiler>
    </ul>,
  );
  act(() => updateJob(job(1, { status: "running", progress: 0.5 })));
  expect(renders).toEqual({ first: 2, second: 1 });
});
