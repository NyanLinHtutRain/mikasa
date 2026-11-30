import type { FamilyInfo, FileInfo_Serialize } from "../bindings";

export const families: FamilyInfo[] = [
  {
    family: "image",
    label: "Images",
    icon: "Image",
    extensions: ["png", "jpg"],
  },
  { family: "audio", label: "Audio", icon: "AudioLines", extensions: ["mp3"] },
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
