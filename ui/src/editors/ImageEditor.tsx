import { convertFileSrc } from "@tauri-apps/api/core";
import { type KeyboardEvent, useEffect, useState } from "react";
import {
  type Crop,
  commands,
  type ImageEdit_Deserialize,
  type ImagePreview,
  type OperationDescriptor_Serialize,
} from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./ImageEditor.module.css";
import AdjustPanel from "./image/AdjustPanel";
import { type AdjustValues, cssFilter, neutral } from "./image/adjust";
import CropBox from "./image/CropBox";
import CropPanel from "./image/CropPanel";
import { fullCrop, type Ratio } from "./image/crop";

const tabs = ["crop", "adjust"] as const;
type Tab = (typeof tabs)[number];

type Props = { descriptor: OperationDescriptor_Serialize };

/** Crop and adjust one image on a preview copy; the backend applies the result at full size. */
export default function ImageEditor({ descriptor }: Props) {
  const file = useStore((state) => state.files[0]);
  const navigate = useStore((state) => state.navigate);
  const startOperation = useStore((state) => state.startOperation);
  const [preview, setPreview] = useState<ImagePreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>(
    () => tabs.find((name) => descriptor.id.endsWith(`.${name}`)) ?? "crop",
  );
  const [crop, setCrop] = useState<Crop | null>(null);
  const [ratio, setRatio] = useState<Ratio>(null);
  const [adjust, setAdjust] = useState<AdjustValues>(neutral);

  useEffect(() => {
    if (!file) return;
    let current = true;
    void commands.previewImage(file.path).then((result) => {
      if (!current) return;
      if (result.status === "ok") {
        setPreview(result.data);
        setCrop(fullCrop(result.data));
      } else {
        setError(result.error.message);
      }
    });
    return () => {
      current = false;
    };
  }, [file]);

  useEffect(() => {
    function onKeyDown(event: globalThis.KeyboardEvent) {
      if (event.key === "Escape") navigate("files");
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [navigate]);

  async function save() {
    const key = descriptor.options.find((f) => f.kind.type === "edit")?.key;
    if (!preview || !crop || !key) return;
    const whole =
      crop.width === preview.width && crop.height === preview.height;
    const value = {
      crop: whole ? null : crop,
      adjust,
    } satisfies ImageEdit_Deserialize;
    const failure = await startOperation(descriptor.id, {
      [key]: { kind: "edit", value },
    });
    if (failure) setError(failure);
    else navigate("files");
  }

  function switchTab(event: KeyboardEvent) {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    const next = tabs[(tabs.indexOf(tab) + 1) % tabs.length];
    setTab(next);
    document.getElementById(`image-tab-${next}`)?.focus();
  }

  return (
    <section aria-label={descriptor.label} className={styles.editor}>
      <header className={styles.header}>
        <h2 className={styles.title}>{file?.name ?? descriptor.label}</h2>
        <button
          type="button"
          className={styles.button}
          onClick={() => navigate("files")}
        >
          {strings.cancel}
        </button>
        <button
          type="button"
          className={styles.save}
          disabled={!preview}
          onClick={() => void save()}
        >
          {strings.save}
        </button>
      </header>
      {error && (
        <p role="alert" className={styles.error}>
          {error}
        </p>
      )}
      <div
        role="tablist"
        aria-label={strings.editorTabs}
        className={styles.tabs}
      >
        {tabs.map((name) => (
          <button
            key={name}
            id={`image-tab-${name}`}
            type="button"
            role="tab"
            aria-selected={tab === name}
            aria-controls="image-tab-panel"
            tabIndex={tab === name ? 0 : -1}
            className={styles.tab}
            onClick={() => setTab(name)}
            onKeyDown={switchTab}
          >
            {strings.imageTabs[name]}
          </button>
        ))}
      </div>
      <div className={styles.body}>
        {preview && crop ? (
          <div className={styles.stage} data-stage>
            <img
              src={convertFileSrc(preview.path)}
              alt={file?.name ?? ""}
              className={styles.image}
              style={{ filter: cssFilter(adjust) }}
              draggable={false}
            />
            <CropBox
              crop={crop}
              size={preview}
              ratio={ratio}
              onChange={setCrop}
            />
          </div>
        ) : (
          !error && <p role="status">{strings.loadingPreview}</p>
        )}
        <div
          id="image-tab-panel"
          role="tabpanel"
          aria-labelledby={`image-tab-${tab}`}
          className={styles.panel}
        >
          {tab === "crop" && preview && crop && (
            <CropPanel
              crop={crop}
              size={preview}
              ratio={ratio}
              onCrop={setCrop}
              onRatio={setRatio}
            />
          )}
          {tab === "adjust" && (
            <AdjustPanel adjust={adjust} onChange={setAdjust} />
          )}
        </div>
      </div>
    </section>
  );
}
