import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { OptionValues } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { operations } from "../test/descriptors";
import { fileInfo } from "../test/files";
import { mockCommands } from "../test/tauri";
import PageOrganizer from "./PageOrganizer";

const labels = strings.organizer;
const report = fileInfo("/docs/report.pdf");

beforeEach(() => {
  useStore.setState({ files: [report], screen: "editor", editing: null });
});

function mockBackend() {
  const startJob = vi.fn((_: { options: OptionValues }) => [1]);
  const pdfThumbnail = vi.fn(
    ({ page }: { page: number }) => `/cache/previews/report-${page}.png`,
  );
  mockCommands({ pdfPageCount: () => 3, pdfThumbnail, startJob });
  mockConvertFileSrc("macos");
  return { startJob, pdfThumbnail };
}

const sentPages = (startJob: ReturnType<typeof mockBackend>["startJob"]) =>
  startJob.mock.lastCall?.[0].options.edit?.value;

async function pageOrder() {
  const grid = await screen.findByRole("list", { name: labels.pages });
  return within(grid)
    .getAllByRole("button")
    .map((page) => page.textContent);
}

test("Alt and arrow keys move the focused page and Save sends the order", async () => {
  const { startJob, pdfThumbnail } = mockBackend();
  render(<PageOrganizer descriptor={operations.organize} />);
  const first = await screen.findByRole("button", { name: "Page 1" });
  first.focus();
  await userEvent.keyboard("{Alt>}{ArrowRight}{ArrowRight}{/Alt}");
  expect(await pageOrder()).toEqual(["Page 2", "Page 3", "Page 1"]);
  expect(screen.getByRole("button", { name: "Page 1" })).toHaveFocus();
  await userEvent.keyboard("{Alt>}{ArrowUp}{/Alt}");
  expect(await pageOrder()).toEqual(["Page 2", "Page 1", "Page 3"]);
  await userEvent.keyboard("{ArrowRight}");
  expect(await pageOrder()).toEqual(["Page 2", "Page 1", "Page 3"]);
  await userEvent.click(screen.getByRole("button", { name: labels.save }));
  expect(sentPages(startJob)).toEqual({
    pages: [
      { page: 2, rotate: 0 },
      { page: 1, rotate: 0 },
      { page: 3, rotate: 0 },
    ],
  });
  expect(pdfThumbnail).toHaveBeenCalledTimes(3);
  expect(useStore.getState().screen).toBe("files");
});

test("selected pages rotate, delete and extract", async () => {
  const { startJob } = mockBackend();
  render(<PageOrganizer descriptor={operations.organize} />);
  const rotateRight = screen.getByRole("button", { name: labels.rotateRight });
  expect(rotateRight).toBeDisabled();
  await userEvent.click(await screen.findByRole("button", { name: "Page 3" }));
  expect(screen.getByRole("button", { name: "Page 3" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await userEvent.click(rotateRight);
  await userEvent.click(screen.getByRole("button", { name: labels.extract }));
  expect(sentPages(startJob)).toEqual({ pages: [{ page: 3, rotate: 90 }] });

  await userEvent.click(screen.getByRole("button", { name: /Page 3/ }));
  await userEvent.click(screen.getByRole("button", { name: "Page 1" }));
  await userEvent.click(screen.getByRole("button", { name: labels.remove }));
  expect(await pageOrder()).toEqual(["Page 2", "Page 3, turned 90°"]);
  await userEvent.click(screen.getByRole("button", { name: labels.save }));
  expect(sentPages(startJob)).toEqual({
    pages: [
      { page: 2, rotate: 0 },
      { page: 3, rotate: 90 },
    ],
  });
});

test("a protected PDF asks for its password to be removed", async () => {
  mockCommands({
    pdfPageCount: () => {
      throw { code: "passwordRequired", message: "Enter it", details: null };
    },
  });
  render(<PageOrganizer descriptor={operations.organize} />);
  expect(await screen.findByRole("alert")).toHaveTextContent(labels.locked);
  expect(screen.getByRole("button", { name: labels.save })).toBeDisabled();
});
