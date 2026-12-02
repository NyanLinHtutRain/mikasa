import { type ClipboardEvent, type FormEvent, useRef, useState } from "react";
import { strings } from "../../strings";
import styles from "./PasteBox.module.css";
import type { Source } from "./source";

type Props = { onChange: (source: Source) => void };

function coversAll(box: HTMLElement) {
  const selected = window.getSelection()?.toString().trim() ?? "";
  // biome-ignore lint/performance/useDomNodeTextContent: innerText keeps the line breaks.
  return selected !== "" && selected === box.innerText.trim();
}

/** An editable area that keeps the clipboard's HTML when content is pasted into it. */
export default function PasteBox({ onChange }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const captured = useRef<Source | null>(null);
  const rich = useRef(false);
  const [empty, setEmpty] = useState(true);

  function report(source: Source) {
    setEmpty(source.text.trim() === "");
    onChange(source);
  }

  function onPaste(event: ClipboardEvent<HTMLDivElement>) {
    const html = event.clipboardData.getData("text/html");
    const text = event.clipboardData.getData("text/plain");
    if (html) rich.current = true;
    const replacesAll =
      box.current !== null && (empty || coversAll(box.current));
    captured.current = replacesAll ? { html: html || null, text } : null;
  }

  function onInput(event: FormEvent<HTMLDivElement>) {
    const element = event.currentTarget;
    // biome-ignore lint/performance/useDomNodeTextContent: innerText keeps the line breaks.
    const text = element.innerText;
    if (text.trim() === "") rich.current = false;
    const source = captured.current ?? {
      html: rich.current ? element.innerHTML : null,
      text,
    };
    captured.current = null;
    report(source);
  }

  return (
    // biome-ignore lint/a11y/useSemanticElements: a textarea cannot receive the clipboard's HTML.
    <div
      ref={box}
      className={styles.box}
      role="textbox"
      tabIndex={0}
      aria-multiline="true"
      aria-label={strings.pasteBoxLabel}
      contentEditable
      data-empty={empty}
      data-placeholder={strings.pasteBoxPlaceholder}
      onPaste={onPaste}
      onInput={onInput}
    />
  );
}
