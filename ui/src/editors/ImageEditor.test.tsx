import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import type { OperationDescriptor_Serialize, OptionValues } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import { operations } from "../test/descriptors";
import { fileInfo } from "../test/files";
import { mockCommands } from "../test/tauri";
import ImageEditor from "./ImageEditor";

const photo = fileInfo("/photos/photo.jpg");
const adjust: OperationDescriptor_Serialize = {
  ...operations.crop,
  id: "image.adjust",
  label: "Adjust",
};

type StartJobArgs = {
  operationId: string;
  paths: string[];
  options: OptionValues;
};

beforeEach(() => {
  useStore.setState({ files: [photo], screen: "editor", editing: null });
});

function mockBackend() {
  const startJob = vi.fn((_: StartJobArgs) => [1]);
  const previewImage = vi.fn(() => ({
    path: "/cache/previews/photo.jpg",
    width: 400,
    height: 300,
  }));
  mockCommands({ previewImage, startJob });
  mockConvertFileSrc("macos");
  return { startJob, previewImage };
}

function sentEdit(startJob: ReturnType<typeof mockBackend>["startJob"]) {
  return startJob.mock.lastCall?.[0].options.region?.value;
}

test("a fixed ratio locks width and height", async () => {
  mockBackend();
  render(<ImageEditor descriptor={operations.crop} />);
  const ratio = await screen.findByRole("combobox", {
    name: strings.aspectRatio,
  });
  await userEvent.selectOptions(ratio, "1:1");
  const width = screen.getByRole("spinbutton", { name: strings.cropWidth });
  const height = screen.getByRole("spinbutton", { name: strings.cropHeight });
  expect(width).toHaveValue(300);
  expect(height).toHaveValue(300);
  fireEvent.change(width, { target: { value: "120" } });
  expect(height).toHaveValue(120);
  fireEvent.change(height, { target: { value: "80" } });
  expect(width).toHaveValue(80);
});

test("a crop-only editor offers just the crop tab", async () => {
  mockBackend();
  render(<ImageEditor descriptor={operations.crop} tabs={["crop"]} />);
  await screen.findByRole("combobox", { name: strings.aspectRatio });
  const tabs = screen.getAllByRole("tab");
  expect(tabs.map((tab) => tab.textContent)).toEqual([strings.imageTabs.crop]);
});

test("arrow keys nudge the crop box and Save sends the crop", async () => {
  const { startJob, previewImage } = mockBackend();
  render(<ImageEditor descriptor={operations.crop} />);
  await userEvent.selectOptions(
    await screen.findByRole("combobox", { name: strings.aspectRatio }),
    "1:1",
  );
  screen.getByRole("button", { name: strings.cropArea }).focus();
  await userEvent.keyboard(
    "{ArrowRight}{ArrowRight}{Shift>}{ArrowLeft}{/Shift}",
  );
  await userEvent.keyboard("{ArrowUp}");
  await userEvent.click(screen.getByRole("button", { name: strings.save }));
  expect(previewImage).toHaveBeenCalledWith({ path: photo.path });
  expect(sentEdit(startJob)).toEqual({
    crop: { x: 42, y: 0, width: 300, height: 300 },
    adjust: { brightness: 1, contrast: 1, saturation: 1, exposure: 0 },
    shapes: [],
    redactions: [],
  });
  expect(startJob.mock.lastCall?.[0]).toMatchObject({
    operationId: "crop",
    paths: [photo.path],
  });
  expect(useStore.getState().screen).toBe("files");
});

test("adjust opens on its tab and previews with CSS filters", async () => {
  const { startJob } = mockBackend();
  render(<ImageEditor descriptor={adjust} />);
  const tab = screen.getByRole("tab", { name: strings.imageTabs.adjust });
  expect(tab).toHaveAttribute("aria-selected", "true");
  fireEvent.change(screen.getByRole("slider", { name: /Brightness/ }), {
    target: { value: "1.5" },
  });
  fireEvent.change(screen.getByRole("slider", { name: /Exposure/ }), {
    target: { value: "-1" },
  });
  const image = await screen.findByRole("img", { name: photo.name });
  expect(image.style.filter).toBe(
    "brightness(0.5) brightness(1.5) contrast(1) saturate(1)",
  );
  await userEvent.click(screen.getByRole("button", { name: strings.save }));
  expect(sentEdit(startJob)).toEqual({
    crop: null,
    adjust: { brightness: 1.5, contrast: 1, saturation: 1, exposure: -1 },
    shapes: [],
    redactions: [],
  });
});

test("annotations and redactions added from the keyboard are saved", async () => {
  const { startJob } = mockBackend();
  render(<ImageEditor descriptor={operations.crop} />);
  await screen.findByRole("img", { name: photo.name });
  await userEvent.click(
    screen.getByRole("tab", { name: strings.imageTabs.annotate }),
  );
  await userEvent.click(
    screen.getByRole("radio", { name: strings.shapeTools.text }),
  );
  const add = screen.getByRole("button", { name: strings.addToMiddle });
  expect(add).toBeDisabled();
  await userEvent.type(
    screen.getByRole("textbox", { name: strings.annotateText }),
    "Hi",
  );
  await userEvent.click(add);
  await userEvent.click(
    screen.getByRole("radio", { name: strings.shapeTools.arrow }),
  );
  await userEvent.click(add);
  await userEvent.click(screen.getByRole("button", { name: strings.undo }));
  await userEvent.click(
    screen.getByRole("tab", { name: strings.imageTabs.redact }),
  );
  await userEvent.click(
    screen.getByRole("radio", { name: strings.redactStyles.blur }),
  );
  await userEvent.click(
    screen.getByRole("button", { name: strings.addToMiddle }),
  );
  await userEvent.click(screen.getByRole("button", { name: strings.save }));
  expect(sentEdit(startJob)).toMatchObject({
    shapes: [
      {
        kind: { type: "text", at: { x: 150, y: 113 }, text: "Hi" },
        color: "#ff0000",
        size: 16,
      },
    ],
    redactions: [
      { area: { x: 150, y: 113, width: 100, height: 75 }, style: "blur" },
    ],
  });
});

test("arrow keys switch tabs and Escape leaves the editor", async () => {
  mockBackend();
  render(<ImageEditor descriptor={operations.crop} />);
  const crop = screen.getByRole("tab", { name: strings.imageTabs.crop });
  crop.focus();
  await userEvent.keyboard("{ArrowRight}");
  expect(
    screen.getByRole("tab", { name: strings.imageTabs.adjust }),
  ).toHaveFocus();
  expect(screen.getByRole("slider", { name: /Contrast/ })).toBeVisible();
  await userEvent.keyboard("{Escape}");
  expect(useStore.getState().screen).toBe("files");
});

test("a preview failure shows the message", async () => {
  mockCommands({
    previewImage: () => {
      throw { code: "unsupported", message: "Not supported.", details: null };
    },
  });
  render(<ImageEditor descriptor={operations.crop} />);
  expect(await screen.findByRole("alert")).toHaveTextContent("Not supported.");
  expect(screen.getByRole("button", { name: strings.save })).toBeDisabled();
});
