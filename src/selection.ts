import type { SelectionItem } from "./types";

export type SelectionView = "grid" | "viewer" | "summary";

export type SelectionState =
  | { kind: "none" }
  | { kind: "items"; items: SelectionItem[]; view: SelectionView };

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

const EMPTY_SELECTION: SelectionState = { kind: "none" };
const EMPTY_ITEMS: SelectionItem[] = [];

export function emptySelection(): SelectionState {
  return EMPTY_SELECTION;
}

export function selectedItems(selection: SelectionState): SelectionItem[] {
  return selection.kind === "items" ? selection.items : EMPTY_ITEMS;
}

export function isFolderView(selection: SelectionState): boolean {
  if (selection.kind === "none") {
    return true;
  }
  if (selection.items.length !== 1) {
    return true;
  }
  return selection.view !== "viewer" || Boolean(selection.items[0]?.isDir);
}

export function selectionFromItems(
  items: SelectionItem[],
  stayInFolder = false,
): SelectionState {
  if (items.length === 0) {
    return emptySelection();
  }
  if (items.length > 1) {
    return { kind: "items", items, view: "summary" };
  }
  const item = items[0];
  if (stayInFolder || !item.isJpeg) {
    return { kind: "items", items, view: "grid" };
  }
  return { kind: "items", items, view: "viewer" };
}

export function selectionAfterContextMenu(options: {
  item: SelectionItem;
  current: SelectionState;
  stayInFolder?: boolean;
}): SelectionState {
  const current = selectedItems(options.current);
  if (current.some((entry) => entry.path === options.item.path)) {
    return options.current;
  }
  return selectionFromItems([options.item], options.stayInFolder);
}

export function selectionAfterClick(options: {
  item: SelectionItem;
  current: SelectionState;
  ordered: SelectionItem[];
  modifiers: ClickModifiers;
  lastClickedPath: string | null;
  stayInFolder?: boolean;
}): { selection: SelectionState; lastClickedPath: string } {
  const next = nextSelection({
    item: options.item,
    current: selectedItems(options.current),
    ordered: options.ordered,
    modifiers: options.modifiers,
    lastClickedPath: options.lastClickedPath,
  });
  return {
    selection: selectionFromItems(next.selected, options.stayInFolder),
    lastClickedPath: next.lastClickedPath,
  };
}
