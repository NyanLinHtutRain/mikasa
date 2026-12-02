import type { CategoryInfo, FileInfo_Serialize } from "../bindings";

export const families: CategoryInfo[] = [
  {
    id: "image",
    label: "Images",
    icon: "Image",
    description: "Convert, resize and tidy pictures",
    extensions: ["png", "jpg"],
  },
  {
    id: "audio",
    label: "Audio",
    icon: "AudioLines",
    description: "Convert, trim and change speed",
    extensions: ["mp3"],
  },
  {
    id: "office",
    label: "Office files",
    icon: "FileStack",
    description: "Word, PowerPoint and Excel to PDF and more",
    extensions: ["docx", "pptx", "xlsx"],
  },
];

export function fileInfo(path: string, isDir = false): FileInfo_Serialize {
  return {
    path,
    name: path.split("/").pop() ?? path,
    size: isDir ? null : 1,
    format: null,
    family: null,
    isDir,
    reason: null,
  };
}

export function inspectPaths({ paths }: { paths: string[] }) {
  return paths.map((path) => fileInfo(path, !path.includes(".")));
}
