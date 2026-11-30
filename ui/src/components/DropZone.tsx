import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useState } from "react";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./DropZone.module.css";

export default function DropZone() {
  const [dragging, setDragging] = useState(false);
  const addPaths = useStore((state) => state.addPaths);

  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      setDragging(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop" && payload.paths.length > 0) {
        void addPaths(payload.paths);
      }
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [addPaths]);

  if (!dragging) return null;
  return (
    <div className={styles.overlay} role="status">
      {strings.dropFiles}
    </div>
  );
}
