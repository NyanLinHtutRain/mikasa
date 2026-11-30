import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import {
  commands,
  type OperationDescriptor_Serialize,
  type PageEdit_Deserialize,
} from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./PageOrganizer.module.css";
import {
  allPages,
  movePage,
  onlyPages,
  type Page,
  rotatePages,
  withoutPages,
} from "./pages/pageList";
import { useThumbnails } from "./pages/useThumbnails";

const moveKeys: Partial<Record<string, number>> = {
  ArrowLeft: -1,
  ArrowUp: -1,
  ArrowRight: 1,
  ArrowDown: 1,
};
const pageId = (page: number) => `organizer-page-${page}`;
const labels = strings.organizer;

type Props = { descriptor: OperationDescriptor_Serialize };

/** Reorders, rotates, deletes and extracts the pages of one PDF on a thumbnail grid. */
export default function PageOrganizer({ descriptor }: Props) {
  const file = useStore((state) => state.files[0]);
  const navigate = useStore((state) => state.navigate);
  const startOperation = useStore((state) => state.startOperation);
  const [count, setCount] = useState(0);
  const [pages, setPages] = useState<Page[]>([]);
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const dragged = useRef<number | null>(null);
  const thumbnails = useThumbnails(file?.path, count);

  useEffect(() => {
    if (!file) return;
    let current = true;
    void commands.pdfPageCount(file.path).then((result) => {
      if (!current) return;
      if (result.status === "ok") {
        setCount(result.data);
        setPages(allPages(result.data));
      } else {
        const locked = result.error.code === "passwordRequired";
        setError(locked ? labels.locked : result.error.message);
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

  function toggle(page: number) {
    const next = new Set(selected);
    if (!next.delete(page)) next.add(page);
    setSelected(next);
  }

  function move(from: number, to: number) {
    setPages(movePage(pages, from, to));
  }

  function moveWithKeys(event: KeyboardEvent, index: number) {
    const offset = moveKeys[event.key];
    if (!event.altKey || offset === undefined) return;
    event.preventDefault();
    flushSync(() => move(index, index + offset));
    document.getElementById(pageId(pages[index].page))?.focus();
  }

  function remove() {
    setPages(withoutPages(pages, selected));
    setSelected(new Set());
  }

  async function save(kept: Page[]) {
    const key = descriptor.options.find((f) => f.kind.type === "edit")?.key;
    if (!key || kept.length === 0) return;
    const value = { pages: kept } satisfies PageEdit_Deserialize;
    const failure = await startOperation(descriptor.id, {
      [key]: { kind: "edit", value },
    });
    if (failure) setError(failure);
    else navigate("files");
  }

  const nothingSelected = selected.size === 0;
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
          disabled={pages.length === 0}
          onClick={() => void save(pages)}
        >
          {labels.save}
        </button>
      </header>
      {error && (
        <p role="alert" className={styles.error}>
          {error}
        </p>
      )}
      <fieldset className={styles.toolbar} disabled={nothingSelected}>
        <legend className={styles.legend}>{labels.selection}</legend>
        <button
          type="button"
          className={styles.button}
          onClick={() => setPages(rotatePages(pages, selected, -90))}
        >
          {labels.rotateLeft}
        </button>
        <button
          type="button"
          className={styles.button}
          onClick={() => setPages(rotatePages(pages, selected, 90))}
        >
          {labels.rotateRight}
        </button>
        <button type="button" className={styles.button} onClick={remove}>
          {labels.remove}
        </button>
        <button
          type="button"
          className={styles.button}
          onClick={() => void save(onlyPages(pages, selected))}
        >
          {labels.extract}
        </button>
      </fieldset>
      <p className={styles.hint}>{labels.hint}</p>
      {count === 0 && !error && <p role="status">{labels.loading}</p>}
      <ol aria-label={labels.pages} className={styles.grid}>
        {pages.map((page, index) => (
          <li
            key={page.page}
            draggable
            onDragStart={() => {
              dragged.current = index;
            }}
            onDragOver={(event) => event.preventDefault()}
            onDrop={() => {
              if (dragged.current !== null) move(dragged.current, index);
              dragged.current = null;
            }}
          >
            <button
              id={pageId(page.page)}
              type="button"
              aria-pressed={selected.has(page.page)}
              className={styles.page}
              onClick={() => toggle(page.page)}
              onKeyDown={(event) => moveWithKeys(event, index)}
            >
              <span className={styles.thumbnail}>
                {thumbnails[page.page] && (
                  <img
                    src={thumbnails[page.page]}
                    alt=""
                    draggable={false}
                    style={{ transform: `rotate(${page.rotate}deg)` }}
                  />
                )}
              </span>
              {labels.page(page.page, page.rotate)}
            </button>
          </li>
        ))}
      </ol>
    </section>
  );
}
