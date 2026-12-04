import {
  Fragment,
  type KeyboardEvent,
  type ReactNode,
  useRef,
  useState,
} from "react";
import styles from "./Grid.module.css";

export type TileFocus = {
  ref: (element: HTMLButtonElement | null) => void;
  tabIndex: 0 | -1;
  onFocus: () => void;
  onKeyDown: (event: KeyboardEvent<HTMLButtonElement>) => void;
};

type Props<T> = {
  label: string;
  items: readonly T[];
  itemKey: (item: T) => string;
  renderItem: (item: T, focus: TileFocus) => ReactNode;
  layout?: "grid" | "row" | "categories";
};

function columnCount(grid: HTMLElement | null): number {
  if (!grid) return 1;
  const tracks = getComputedStyle(grid).gridTemplateColumns.split(" ");
  return Math.max(tracks.filter(Boolean).length, 1);
}

function nextIndex(key: string, index: number, last: number, columns: number) {
  switch (key) {
    case "ArrowRight":
      return Math.min(index + 1, last);
    case "ArrowLeft":
      return Math.max(index - 1, 0);
    case "ArrowDown":
      return Math.min(index + columns, last);
    case "ArrowUp":
      return Math.max(index - columns, 0);
    case "Home":
      return 0;
    case "End":
      return last;
    default:
      return null;
  }
}

export default function Grid<T>({
  label,
  items,
  itemKey,
  renderItem,
  layout = "grid",
}: Props<T>) {
  const gridRef = useRef<HTMLFieldSetElement>(null);
  const tiles = useRef<(HTMLButtonElement | null)[]>([]);
  const [active, setActive] = useState(0);
  const current = Math.min(active, items.length - 1);

  function moveFocus(event: KeyboardEvent<HTMLButtonElement>) {
    const columns = columnCount(gridRef.current);
    const next = nextIndex(event.key, current, items.length - 1, columns);
    if (next === null) return;
    event.preventDefault();
    setActive(next);
    tiles.current[next]?.focus();
  }

  return (
    <fieldset ref={gridRef} aria-label={label} className={styles[layout]}>
      {items.map((item, index) => (
        <Fragment key={itemKey(item)}>
          {renderItem(item, {
            ref: (element) => {
              tiles.current[index] = element;
            },
            tabIndex: index === current ? 0 : -1,
            onFocus: () => setActive(index),
            onKeyDown: moveFocus,
          })}
        </Fragment>
      ))}
    </fieldset>
  );
}
