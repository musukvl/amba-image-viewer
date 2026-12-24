import type { FileMetadata, FolderEntry, SelectionItem } from "./types";
import { isFolderView, selectedItems, type SelectionState } from "./selection";

export function folderStatus(
  entries: FolderEntry[],
  shotCount = entries.filter((entry) => entry.isJpeg).length,
): string {
  return `${entries.length} items, ${shotCount} photoshots`;
}

export function folderName(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  if (!trimmed) {
    return path;
  }
  const slash = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  return slash >= 0 ? trimmed.slice(slash + 1) || trimmed : trimmed;
}

export function gpsScanStatus(folder: string): string {
  return `scanning folder ${folderName(folder)} for gps`;
}

export function openingFolderStatus(folder: string): string {
  return `opening folder ${folderName(folder)}`;
}

export function readingMetadataStatus(name: string): string {
  return `reading ${name} metadata`;
}

export function loadingImageStatus(name: string): string {
  return `loading ${name}`;
}

export function loadingHistogramStatus(name: string): string {
  return `loading histogram for ${name}`;
}

export const OPERATION_ORDER = [
  "startup",
  "folder",
  "thumbnails",
  "gps",
  "metadata",
  "image",
  "histogram",
] as const;

export function operationsStatus(operations: Record<string, string>): string | null {
  const messages = OPERATION_ORDER.map((id) => operations[id]).filter(Boolean);
  return messages.length > 0 ? messages.join(" · ") : null;
}

export function selectionStatus(options: {
  selection: SelectionState;
  entries: FolderEntry[];
  jpegEntries: FolderEntry[];
  metadata: FileMetadata | null;
  shotCount?: number;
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
  return folderStatus(options.entries, options.shotCount);
}

export function selectedJpegStatus(item: SelectionItem): string {
  return item.name;
}
