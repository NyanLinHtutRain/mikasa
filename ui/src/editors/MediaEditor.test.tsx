import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { MediaPreview, OptionValues } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { operations } from "../test/descriptors";
import { fileInfo } from "../test/files";
import { mockCommands } from "../test/tauri";
import MediaEditor from "./MediaEditor";
import { formatTime } from "./media/marks";

const labels = strings.media;
const clip = fileInfo("/videos/clip.mp4");

beforeEach(() => {
  useStore.setState({ files: [clip], screen: "editor", editing: null });
  let paused = true;
  vi.spyOn(HTMLMediaElement.prototype, "paused", "get").mockImplementation(
    () => paused,
  );
  vi.spyOn(HTMLMediaElement.prototype, "play").mockImplementation(
    async function (this: HTMLMediaElement) {
      paused = false;
      this.dispatchEvent(new Event("play"));
    },
  );
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(function (
    this: HTMLMediaElement,
  ) {
    paused = true;
    this.dispatchEvent(new Event("pause"));
  });
});

function mockBackend(preview: Partial<MediaPreview> = {}) {
  const startJob = vi.fn((_: { options: OptionValues }) => [1]);
  const mediaWaveform = vi.fn(() => [0.5, 1, null, 0.25]);
  const previewMedia = vi.fn(() => ({
    path: "/videos/clip.mp4",
    duration: 30,
    video: true,
    ...preview,
  }));
  mockCommands({ previewMedia, mediaWaveform, startJob });
  mockConvertFileSrc("macos");
  return { startJob, mediaWaveform, previewMedia };
}

const sentRanges = (startJob: ReturnType<typeof mockBackend>["startJob"]) =>
  startJob.mock.lastCall?.[0].options.edit?.value;

async function position() {
  const slider = await screen.findByRole("slider", { name: labels.position });
  return Number(slider.getAttribute("aria-valuenow"));
}

test("arrow keys, Home and End move the playhead within the file", async () => {
  mockBackend();
  render(<MediaEditor descriptor={operations.trim} />);
  expect(await position()).toBe(0);
  await userEvent.keyboard("{ArrowRight}{ArrowRight}");
  expect(await position()).toBe(2);
  await userEvent.keyboard("{Shift>}{ArrowRight}{/Shift}{ArrowLeft}");
  expect(await position()).toBe(11);
  await userEvent.keyboard("{End}{ArrowRight}");
  expect(await position()).toBe(30);
  await userEvent.keyboard("{Home}{ArrowLeft}");
  expect(await position()).toBe(0);
});

test("I and O mark a range and Save sends ranges, points and the current time", async () => {
  const { startJob, previewMedia, mediaWaveform } = mockBackend();
  render(<MediaEditor descriptor={operations.trim} />);
  await screen.findByRole("slider", { name: labels.position });
  await userEvent.keyboard("o");
  expect(screen.queryByRole("list", { name: labels.marks })).toBeNull();
  await userEvent.keyboard("{ArrowRight}i{Shift>}{ArrowRight}{/Shift}o");
  const marks = screen.getByRole("list", { name: labels.marks });
  const range = labels.range(formatTime(1), formatTime(11));
  expect(within(marks).getByText(range)).toBeInTheDocument();
  await userEvent.keyboard("{ArrowRight}");
  await userEvent.click(screen.getByRole("button", { name: labels.addPoint }));
  await userEvent.click(screen.getByRole("button", { name: strings.save }));
  expect(previewMedia).toHaveBeenCalledWith({ path: clip.path });
  expect(mediaWaveform).not.toHaveBeenCalled();
  expect(sentRanges(startJob)).toEqual({
    ranges: [{ start: 1, end: 11 }],
    points: [12],
    current: 12,
  });
});

test("the tool's options show in the editor and Save sends them with the marks", async () => {
  const { startJob } = mockBackend();
  render(<MediaEditor descriptor={operations.split} />);
  const mode = await screen.findByRole("combobox", { name: "Mode" });
  expect(screen.getByRole("spinbutton", { name: "Quality" })).toBeVisible();
  await userEvent.selectOptions(mode, "target");
  expect(screen.queryByRole("spinbutton", { name: "Quality" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: strings.save }));
  const options = startJob.mock.lastCall?.[0].options;
  expect(options?.mode).toEqual({ kind: "text", value: "target" });
  expect(options?.quality).toBeUndefined();
  expect(options?.targetSize).toEqual({
    kind: "bytes",
    value: 2 * 1024 * 1024,
  });
  expect(options?.edit?.kind).toBe("edit");
});
test("Mark out waits for an in point before it and marks can be removed", async () => {
  mockBackend();
  render(<MediaEditor descriptor={operations.trim} />);
  const markOut = await screen.findByRole("button", { name: labels.markOut });
  expect(markOut).toBeDisabled();
  await userEvent.keyboard("{ArrowRight}{ArrowRight}");
  await userEvent.click(screen.getByRole("button", { name: labels.markIn }));
  expect(markOut).toBeDisabled();
  await userEvent.keyboard("{ArrowRight}");
  await userEvent.click(markOut);
  await userEvent.click(screen.getByRole("button", { name: labels.addPoint }));
  const range = labels.range(formatTime(2), formatTime(3));
  await userEvent.click(
    screen.getByRole("button", { name: strings.remove(range) }),
  );
  const marks = screen.getByRole("list", { name: labels.marks });
  expect(
    within(marks)
      .getAllByRole("listitem")
      .map((i) => i.firstChild?.textContent),
  ).toEqual([labels.point(formatTime(3))]);
});

test("Space plays and pauses without doubling up on a focused button", async () => {
  mockBackend();
  render(<MediaEditor descriptor={operations.trim} />);
  await screen.findByRole("slider", { name: labels.position });
  await userEvent.keyboard(" ");
  const pause = screen.getByRole("button", { name: labels.pause });
  pause.focus();
  await userEvent.keyboard(" ");
  expect(screen.getByRole("button", { name: labels.play })).toHaveFocus();
});

test("audio files show a waveform and Escape goes back", async () => {
  const { mediaWaveform } = mockBackend({ video: false });
  const { container } = render(<MediaEditor descriptor={operations.trim} />);
  await screen.findByRole("slider", { name: labels.position });
  expect(mediaWaveform).toHaveBeenCalledWith({ path: clip.path });
  await vi.waitFor(() =>
    expect(container.querySelector("svg path")).not.toBeNull(),
  );
  expect(container.querySelector("audio")).not.toBeNull();
  await userEvent.keyboard("{Escape}");
  expect(useStore.getState().screen).toBe("files");
});

test("a preview that fails shows the error", async () => {
  mockCommands({
    previewMedia: () => {
      throw { code: "unsupported", message: "Not supported.", details: null };
    },
  });
  render(<MediaEditor descriptor={operations.trim} />);
  expect(await screen.findByRole("alert")).toHaveTextContent("Not supported.");
});
