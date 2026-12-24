import type { DragEvent, MouseEvent } from "react";
import { AMBA_DRAG_TYPE } from "../format";
import type { FolderEntry, ThumbnailResult } from "../types";

type FolderGridProps = {
  entries: FolderEntry[];
  selectedPaths: Set<string>;
  thumbnails: Record<string, ThumbnailResult | undefined>;
  onSelect: (entry: FolderEntry, event: MouseEvent) => void;
  onOpen: (entry: FolderEntry) => void;
  onContextMenuItem?: (entry: FolderEntry, event: MouseEvent) => void;
  onDragStartItem?: (path: string, event: DragEvent<HTMLElement>) => void;
};

function thumbnailBody(entry: FolderEntry, thumb: ThumbnailResult | undefined) {
  if (thumb?.error) {
    return (
      <span className="thumb-placeholder thumb-error" title={thumb.error}>
        Error
      </span>
    );
  }
  if (thumb?.dataUrl) {
    return <img src={thumb.dataUrl} alt={entry.name} />;
  }
  if (!thumb) {
    return <span className="thumb-placeholder">Loading…</span>;
  }
  return <span className="thumb-placeholder">No preview</span>;
}

export function FolderGrid({
  entries,
  selectedPaths,
  thumbnails,
  onSelect,
  onOpen,
  onContextMenuItem,
  onDragStartItem,
}: FolderGridProps) {
  const jpegs = entries.filter((entry) => entry.isJpeg);
  if (jpegs.length === 0) {
    return <p className="placeholder">This folder has no JPEG files.</p>;
  }

  return (
    <div className="folder-grid">
      {jpegs.map((entry) => {
        const thumb = thumbnails[entry.path];
        const selected = selectedPaths.has(entry.path);
        return (
          <button
            key={entry.path}
            type="button"
            className={`thumb-card${selected ? " selected" : ""}`}
            draggable
            onDragStart={(event) => {
              event.dataTransfer.setData(AMBA_DRAG_TYPE, entry.path);
              event.dataTransfer.effectAllowed = "copyMove";
              onDragStartItem?.(entry.path, event);
            }}
            onClick={(event) => onSelect(entry, event)}
            onDoubleClick={() => onOpen(entry)}
            onContextMenu={(event) => {
              event.preventDefault();
              event.stopPropagation();
              onContextMenuItem?.(entry, event);
            }}
          >
            <div className="thumb-frame">{thumbnailBody(entry, thumb)}</div>
            <span className="thumb-name">{entry.name}</span>
          </button>
        );
      })}
    </div>
  );
}
