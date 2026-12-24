import type { FileMetadata, FolderEntry, SelectionItem } from "./types";
import { isFolderView, selectedItems, type SelectionState } from "./selection";

export function folderStatus(entries: FolderEntry[]): string {
  const jpegCount = entries.filter((entry) => entry.isJpeg).length;
  return `${entries.length} items, ${jpegCount} JPEGs`;
}

export function selectionStatus(options: {
  selection: SelectionState;
  entries: FolderEntry[];
  jpegEntries: FolderEntry[];
  metadata: FileMetadata | null;
}): string {
  const selected = selectedItems(options.selection);
  if (selected.length > 1) {
    return `${selected.length} selected`;
  }
  if (selected.length === 1 && !selected[0].isDir) {
    const jpeg = options.jpegEntries.find((entry) => entry.path === selected[0].path);
    return jpeg &&
      options.metadata?.path === jpeg.path &&
      options.metadata.width &&
      options.metadata.height
      ? `${selected[0].name}  ${options.metadata.width}×${options.metadata.height}`
      : selected[0].name;
  }
  if (!isFolderView(options.selection) && selected[0]) {
    return selected[0].name;
  }
  return folderStatus(options.entries);
}

export function selectedJpegStatus(item: SelectionItem): string {
  return item.name;
}
