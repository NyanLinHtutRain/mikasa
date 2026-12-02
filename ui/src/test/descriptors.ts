import type {
  EngineId,
  EngineStatus_Serialize,
  ListedOperation_Serialize,
  OperationDescriptor_Serialize,
  OptionField_Serialize,
} from "../bindings";

function descriptor(
  id: string,
  label: string,
  rest: Partial<OperationDescriptor_Serialize> = {},
): OperationDescriptor_Serialize {
  return {
    id,
    group: "tools",
    label,
    icon: "File",
    description: "",
    options: [],
    editor: null,
    requires: [],
    platforms: [],
    ...rest,
  };
}
function field(
  key: string,
  label: string,
  kind: OptionField_Serialize["kind"],
  rest: Partial<OptionField_Serialize> = {},
): OptionField_Serialize {
  return { key, label, kind, default: null, visibleIf: null, ...rest };
}
export const fields = {
  mode: field(
    "mode",
    "Mode",
    {
      type: "select",
      choices: [
        { value: "preset", label: "Preset" },
        { value: "target", label: "Target size" },
      ],
    },
    { default: { kind: "text", value: "preset" } },
  ),
  quality: field(
    "quality",
    "Quality",
    { type: "number", min: 1, max: 100, step: 1, unit: "%" },
    {
      default: { kind: "number", value: 85 },
      visibleIf: { key: "mode", equals: { kind: "text", value: "preset" } },
    },
  ),
  targetSize: field(
    "targetSize",
    "Target size",
    { type: "fileSize" },
    {
      default: { kind: "bytes", value: 2 * 1024 * 1024 },
      visibleIf: { key: "mode", equals: { kind: "text", value: "target" } },
    },
  ),
  keepMetadata: field(
    "keepMetadata",
    "Keep metadata",
    { type: "toggle" },
    { default: { kind: "bool", value: true } },
  ),
  title: field(
    "title",
    "Title",
    { type: "text" },
    { default: { kind: "text", value: "Report" } },
  ),
  password: field("password", "Password", { type: "password" }),
  background: field(
    "background",
    "Background",
    { type: "color" },
    { default: { kind: "text", value: "#ffffff" } },
  ),
  pages: field(
    "pages",
    "Pages",
    { type: "pageRanges" },
    { default: { kind: "text", value: "1-end" } },
  ),
  order: field("order", "Order", { type: "order" }),
  region: field("region", "Region", { type: "edit", editor: "image" }),
  pageEdit: field("edit", "Pages", { type: "edit", editor: "pages" }),
  mediaEdit: field("edit", "Ranges", { type: "edit", editor: "media" }),
};
export const operations = {
  toSomething: descriptor("convert.toSomething", "Something", {
    group: "convert",
  }),
  toOther: descriptor("convert.toOther", "Other", { group: "convert" }),
  toOffice: descriptor("convert.toOffice", "Docx", {
    group: "convert",
    requires: ["libreOffice"],
  }),
  compress: descriptor("compress", "Compress", {
    description: "Make files smaller.",
    options: [
      fields.mode,
      fields.quality,
      fields.targetSize,
      fields.keepMetadata,
    ],
  }),
  office: descriptor("office", "Office", {
    description: "Turn Office files into PDF.",
    requires: ["libreOffice"],
    options: [fields.title],
  }),
  crop: descriptor("crop", "Crop", {
    description: "Cut a picture down.",
    editor: "image",
    options: [fields.region],
  }),
  organize: descriptor("pdf.organize", "Organize pages", {
    editor: "pages",
    options: [fields.pageEdit],
  }),
  trim: descriptor("media.trim", "Trim", {
    editor: "media",
    options: [fields.mediaEdit],
  }),
  split: descriptor("media.split", "Split", {
    editor: "media",
    options: [fields.mediaEdit, fields.mode, fields.quality, fields.targetSize],
  }),
};
export function listed(
  descriptor: OperationDescriptor_Serialize,
  missingEngines: EngineId[] = [],
): ListedOperation_Serialize {
  return { descriptor, missingEngines };
}
export const engines: EngineStatus_Serialize[] = [
  {
    id: "libreOffice",
    label: "LibreOffice",
    available: false,
    installUrl: "https://www.libreoffice.org/download/",
  },
];
