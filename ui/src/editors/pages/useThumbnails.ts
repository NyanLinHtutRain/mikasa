import { convertFileSrc } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { commands } from "../../bindings";

/** Loads the thumbnails of pages 1 to `count` of `path` one after another. */
export function useThumbnails(path: string | undefined, count: number) {
  const [thumbnails, setThumbnails] = useState<Record<number, string>>({});
  useEffect(() => {
    if (!path) return;
    let current = true;
    void (async () => {
      for (let page = 1; page <= count && current; page++) {
        const result = await commands.pdfThumbnail(path, page);
        if (!current || result.status === "error") continue;
        const source = convertFileSrc(result.data);
        setThumbnails((loaded) => ({ ...loaded, [page]: source }));
      }
    })();
    return () => {
      current = false;
    };
  }, [path, count]);
  return thumbnails;
}
