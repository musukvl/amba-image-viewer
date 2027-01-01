import formats from "../electron/image-formats.json";
import textFormats from "../electron/text-formats.json";
import { locationKey, parentPath } from "./format";
import type { SelectionItem } from "./types";

export type SelectionView = "grid" | "viewer" | "summary";

export type SelectionState =
  { kind: "none" } | { kind: "items"; items: SelectionItem[]; view: SelectionView };

export type ClickModifiers = {
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
};

export function commandPath(item: SelectionItem): string {
  return item.rowPath ?? item.path;
}

export function actionablePaths(
  paths: string[],
  currentFolder: string,
): string[] {
  // A tree range can contain an ancestor of the active folder.
  const protectedPaths = new Set<string>();
  for (let path = currentFolder; path && !protectedPaths.has(locationKey(path)); path = parentPath(path)) {
    protectedPaths.add(locationKey(path));
  }
  return paths.filter(path => !protectedPaths.has(locationKey(path)));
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
    const matches = (entry: SelectionItem) => item.rowPath && entry.rowPath
      ? entry.rowPath === item.rowPath
      : entry.path === item.path;
    return {
      selected: current.some(matches)
        ? current.filter(entry => !matches(entry))
        : [...current, item],
      lastClickedPath: item.path,
    };
  }
  return { selected: [item], lastClickedPath: item.path };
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

export function isViewable(item: SelectionItem): boolean {
  if (item.isDir) return false;
  if (item.isJpeg) return true; // Includes cards representing a RAW shot.
  return hasViewerExtension(item.name);
}

export function textFormat(name: string): string | null {
  const dot = name.lastIndexOf(".");
  const ext = name.slice(dot + 1).toLowerCase();
  return dot > 0 && Object.prototype.hasOwnProperty.call(textFormats, ext)
    ? textFormats[ext as keyof typeof textFormats] : null;
}

export function hasViewerExtension(name: string): boolean {
  const dot = name.lastIndexOf(".");
  return textFormat(name) !== null || (dot > 0 && Object.prototype.hasOwnProperty.call(formats, name.slice(dot + 1).toLowerCase()));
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
  if (stayInFolder || !isViewable(item)) {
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
  if (current.some(entry => entry.path === options.item.path && entry.rowPath === options.item.rowPath)) {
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
