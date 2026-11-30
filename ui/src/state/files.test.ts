import { beforeEach, expect, test } from "vitest";
import { fileInfo } from "../test/files";
import { useStore } from "./store";

beforeEach(() => {
  useStore.getState().clearFiles();
});

test("adding files skips paths that are already selected", () => {
  const { addFiles } = useStore.getState();
  addFiles([fileInfo("/a.txt"), fileInfo("/b.txt"), fileInfo("/a.txt")]);
  addFiles([fileInfo("/b.txt"), fileInfo("/c")]);
  expect(useStore.getState().files.map((file) => file.path)).toEqual([
    "/a.txt",
    "/b.txt",
    "/c",
  ]);
});

test("files can be removed one at a time or all at once", () => {
  const { addFiles, removeFile, clearFiles } = useStore.getState();
  addFiles([fileInfo("/a.txt"), fileInfo("/b.txt")]);
  removeFile("/a.txt");
  expect(useStore.getState().files.map((file) => file.path)).toEqual([
    "/b.txt",
  ]);
  clearFiles();
  expect(useStore.getState().files).toEqual([]);
});
