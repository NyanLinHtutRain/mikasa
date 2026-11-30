import { strings } from "../../strings";
import styles from "../ImageEditor.module.css";
import { type Pen, penSize, SIZE_MAX, shapeTools } from "./marks";

type Props = {
  pen: Pen;
  onPen: (pen: Pen) => void;
  onAdd: () => void;
  onUndo: (() => void) | null;
};

export default function AnnotatePanel({ pen, onPen, onAdd, onUndo }: Props) {
  function changeSize(value: string) {
    const size = Math.round(Number(value));
    if (!Number.isFinite(size) || size < 1 || size > SIZE_MAX) return;
    onPen(
      pen.tool === "text"
        ? { ...pen, textSize: size }
        : { ...pen, lineSize: size },
    );
  }
  const canAdd =
    pen.tool !== "freehand" && (pen.tool !== "text" || pen.text.trim() !== "");
  return (
    <>
      <fieldset className={styles.choices}>
        <legend>{strings.annotateTool}</legend>
        {shapeTools.map((tool) => (
          <label key={tool}>
            <input
              type="radio"
              name="annotate-tool"
              checked={pen.tool === tool}
              onChange={() => onPen({ ...pen, tool })}
            />
            {strings.shapeTools[tool]}
          </label>
        ))}
      </fieldset>
      {pen.tool === "text" && (
        <label className={styles.field}>
          {strings.annotateText}
          <input
            type="text"
            maxLength={500}
            value={pen.text}
            onChange={(event) => onPen({ ...pen, text: event.target.value })}
          />
        </label>
      )}
      <label className={styles.field}>
        {strings.annotateColor}
        <input
          type="color"
          value={pen.color}
          onChange={(event) => onPen({ ...pen, color: event.target.value })}
        />
      </label>
      <label className={styles.field}>
        {strings.annotateSize}
        <input
          type="number"
          min={1}
          max={SIZE_MAX}
          value={penSize(pen)}
          onChange={(event) => changeSize(event.target.value)}
        />
      </label>
      <div className={styles.actions}>
        <button
          type="button"
          className={styles.button}
          disabled={!canAdd}
          onClick={onAdd}
        >
          {strings.addToMiddle}
        </button>
        <button
          type="button"
          className={styles.button}
          disabled={!onUndo}
          onClick={() => onUndo?.()}
        >
          {strings.undo}
        </button>
      </div>
      <p className={styles.hint}>{strings.annotateHint}</p>
    </>
  );
}
