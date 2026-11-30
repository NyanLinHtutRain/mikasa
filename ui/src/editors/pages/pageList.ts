/** One page of the organized PDF: its number in the original and its added clockwise turn. */
export type Page = { page: number; rotate: number };

export const allPages = (count: number): Page[] =>
  Array.from({ length: count }, (_, index) => ({ page: index + 1, rotate: 0 }));

export function movePage(pages: Page[], from: number, to: number): Page[] {
  if (to < 0 || to >= pages.length || from === to) return pages;
  const next = [...pages];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved);
  return next;
}

export function rotatePages(
  pages: Page[],
  selected: ReadonlySet<number>,
  degrees: number,
): Page[] {
  return pages.map((page) =>
    selected.has(page.page)
      ? { ...page, rotate: (page.rotate + degrees + 360) % 360 }
      : page,
  );
}

export const withoutPages = (pages: Page[], selected: ReadonlySet<number>) =>
  pages.filter((page) => !selected.has(page.page));

export const onlyPages = (pages: Page[], selected: ReadonlySet<number>) =>
  pages.filter((page) => selected.has(page.page));
