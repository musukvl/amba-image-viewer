import type { SelectionItem } from "./types";

export type ClickModifiers = {
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
};

export function actionableSelection(
  items: SelectionItem[],
  currentFolder: string,
): SelectionItem[] {
  return items.filter((item) => item.path !== currentFolder);
}

export function nextSelection(options: {
  item: SelectionItem;
  current: SelectionItem[];
  ordered: SelectionItem[];
  modifiers: ClickModifiers;
  lastClickedPath: string | null;
}): { selected: SelectionItem[]; lastClickedPath: string } {
  const { item, current, ordered, modifiers, lastClickedPath } = options;
  const additive = modifiers.ctrlKey || modifiers.metaKey;
  if (modifiers.shiftKey && lastClickedPath) {
    const start = ordered.findIndex((entry) => entry.path === lastClickedPath);
    const end = ordered.findIndex((entry) => entry.path === item.path);
    if (start >= 0 && end >= 0) {
      const [from, to] = start < end ? [start, end] : [end, start];
      return { selected: ordered.slice(from, to + 1), lastClickedPath };
    }
  }
  if (additive) {
    const exists = current.some((entry) => entry.path === item.path);
    return {
      selected: exists
        ? current.filter((entry) => entry.path !== item.path)
        : [...current, item],
      lastClickedPath: item.path,
    };
  }
  return { selected: [item], lastClickedPath: item.path };
}

export function trashPathsForUi(options: {
  selected: SelectionItem[];
  currentFolder: string;
  contextPath?: string | null;
}): string[] {
  const source =
    options.contextPath &&
    !options.selected.some((item) => item.path === options.contextPath)
      ? options.selected.filter((item) => item.path === options.contextPath)
      : options.selected;
  const items =
    options.contextPath && source.length === 0
      ? [{ path: options.contextPath } as SelectionItem]
      : source;
  return actionableSelection(items, options.currentFolder).map((item) => item.path);
}

export function deleteShortcutPaths(
  selected: SelectionItem[],
  currentFolder: string,
): string[] {
  return actionableSelection(selected, currentFolder).map((item) => item.path);
}
