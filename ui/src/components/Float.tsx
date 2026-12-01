import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { File, Folder, X } from "lucide-react";
import { type DragEvent, useEffect, useState } from "react";
import { commands, type FloatPreview_Serialize } from "../bindings";
import { strings } from "../strings";
import styles from "./Float.module.css";

/** Starts a native drag of the item through tauri-plugin-drag; dropping it copies the file. */
function dragOut(preview: FloatPreview_Serialize) {
  return invoke("plugin:drag|start_drag", {
    item: [preview.path],
    image: preview.dragIcon,
    options: { mode: "copy" },
    onEvent: new Channel(),
  });
}

function close() {
  void getCurrentWindow().close();
}

/** A Float window: the item's preview, dragged out into other apps. */
export default function Float() {
  const [preview, setPreview] = useState<FloatPreview_Serialize | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    void commands.floatPreview().then((result) => {
      if (!current) return;
      if (result.status === "ok") setPreview(result.data);
      else setError(result.error.message);
    });
    return () => {
      current = false;
    };
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const startDrag = (event: DragEvent) => {
    event.preventDefault();
    if (!preview) return;
    dragOut(preview).catch(() => setError(strings.float.dragFailed));
  };

  return (
    <div className={styles.float}>
      <header className={styles.bar} data-tauri-drag-region>
        <span
          className={styles.name}
          title={preview?.name}
          data-tauri-drag-region
        >
          {preview?.name}
        </span>
        <button
          type="button"
          className={styles.close}
          aria-label={strings.float.close}
          onClick={close}
        >
          <X aria-hidden="true" size={14} />
        </button>
      </header>
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      {preview && (
        // biome-ignore lint/a11y/noStaticElementInteractions: dragging out needs a pointer; Close and Escape work by keyboard.
        <div
          className={styles.item}
          title={strings.float.drag}
          draggable
          onDragStart={startDrag}
        >
          {preview.image ? (
            <img
              src={convertFileSrc(preview.image)}
              alt={preview.name}
              draggable={false}
            />
          ) : preview.isDir ? (
            <Folder role="img" aria-label={preview.name} size={56} />
          ) : (
            <File role="img" aria-label={preview.name} size={56} />
          )}
        </div>
      )}
    </div>
  );
}
