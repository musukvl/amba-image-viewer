import { useEffect, useMemo, useRef, useState, type DragEvent, type MouseEvent } from "react";
import { prioritize } from "../thumbnailQueue";
import { AMBA_DRAG_TYPE } from "../format";
import { FileName } from "./FileName";
import type { FolderEntry, ThumbnailResult } from "../types";

type FolderGridProps = {
  entries: FolderEntry[];
  previewName: (entry: FolderEntry) => string;
  onVisible?: (entries: FolderEntry[]) => void;
  selectedPaths: Set<string>;
  previewKeys: Map<string, string>;
  thumbnails: Record<string, ThumbnailResult | undefined>;
  onSelect: (entry: FolderEntry, event: MouseEvent) => void;
  onOpen: (entry: FolderEntry) => void;
  onContextMenuItem?: (entry: FolderEntry, event: MouseEvent) => void;
  onDragStartItem?: (path: string, event: DragEvent<HTMLElement>) => void;
};

const MIN_CARD_WIDTH = 124;
const GRID_GAP = 10;
const CARD_HEIGHT = 124;
const OVERSCAN_ROWS = 2;

function thumbnailBody(name: string, thumb: ThumbnailResult | undefined) {
  if (thumb?.error) {
    return (
      <span className="thumb-placeholder thumb-error" title={thumb.error}>
        Error
      </span>
    );
  }
  if (thumb?.url) {
    return <img src={thumb.url} alt={name} />;
  }
  if (!thumb) {
    return <span className="thumb-placeholder">Loading…</span>;
  }
  return <span className="thumb-placeholder">No preview</span>;
}

export function FolderGrid({
  entries,
  previewName,
  onVisible,
  selectedPaths,
  thumbnails,
  previewKeys,
  onSelect,
  onOpen,
  onContextMenuItem,
  onDragStartItem,
}: FolderGridProps) {
  const jpegs = useMemo(() => entries.filter((entry) => entry.isJpeg), [entries]);
  const scrollerRef = useRef<HTMLDivElement | null>(null);
  const [viewport, setViewport] = useState({ width: 0, height: 0, scrollTop: 0 });

  useEffect(() => {
    const scroller = scrollerRef.current;
    if (!scroller) {
      return;
    }
    const update = () => {
      setViewport({
        width: scroller.clientWidth,
        height: scroller.clientHeight,
        scrollTop: scroller.scrollTop,
      });
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(scroller);
    scroller.addEventListener("scroll", update, { passive: true });
    return () => {
      observer.disconnect();
      scroller.removeEventListener("scroll", update);
    };
  }, [jpegs.length]);

  const columns = Math.max(
    1,
    Math.floor(
      (Math.max(viewport.width, MIN_CARD_WIDTH) + GRID_GAP) / (MIN_CARD_WIDTH + GRID_GAP),
    ),
  );
  const rowHeight = CARD_HEIGHT + GRID_GAP;
  const rowCount = Math.ceil(jpegs.length / columns);
  const startRow = Math.max(0, Math.floor(viewport.scrollTop / rowHeight) - OVERSCAN_ROWS);
  const visibleRows =
    Math.ceil(Math.max(viewport.height, rowHeight) / rowHeight) + OVERSCAN_ROWS * 2;
  const endRow = Math.min(rowCount, startRow + visibleRows);
  const startIndex = startRow * columns;
  const endIndex = Math.min(jpegs.length, endRow * columns);
  const visible = useMemo(() => jpegs.slice(startIndex, endIndex), [jpegs, startIndex, endIndex]);
  useEffect(() => {
    if (!viewport.width) return;
    const first = (Math.floor(viewport.scrollTop / rowHeight) - startRow) * columns;
    const last = (Math.ceil((viewport.scrollTop + viewport.height) / rowHeight) - startRow) * columns;
    onVisible?.(prioritize(visible, first, last));
  }, [columns, onVisible, rowHeight, startRow, viewport, visible]);

  useEffect(() => {
    const scroller = scrollerRef.current;
    if (!scroller || selectedPaths.size !== 1) {
      return;
    }
    const selectedPath = [...selectedPaths][0];
    const index = jpegs.findIndex((entry) => entry.path === selectedPath);
    if (index < 0) {
      return;
    }
    const row = Math.floor(index / columns);
    const top = row * rowHeight;
    const bottom = top + CARD_HEIGHT;
    if (top < scroller.scrollTop) {
      scroller.scrollTop = top;
    } else if (bottom > scroller.scrollTop + scroller.clientHeight) {
      scroller.scrollTop = bottom - scroller.clientHeight;
    }
  }, [columns, jpegs, rowHeight, selectedPaths]);

  if (jpegs.length === 0) {
    return <p className="placeholder">This folder has no photoshots.</p>;
  }

  const cardWidth =
    columns === 0
      ? MIN_CARD_WIDTH
      : (Math.max(viewport.width, MIN_CARD_WIDTH) - GRID_GAP * (columns - 1)) / columns;

  return (
    <div className="folder-grid" ref={scrollerRef}>
      <div
        className="folder-grid-sizer"
        style={{ height: Math.max(rowCount * rowHeight - GRID_GAP, 0) }}
      >
        {visible.map((entry, offset) => {
          const index = startIndex + offset;
          const row = Math.floor(index / columns);
          const column = index % columns;
          const cached = thumbnails[entry.path];
          const thumb = cached?.revision === previewKeys.get(entry.path) ? cached : undefined;
          const selected = selectedPaths.has(entry.path);
          const name = previewName(entry);
          return (
            <button
              key={entry.path}
              type="button"
              className={`thumb-card${selected ? " selected" : ""}`}
              style={{
                position: "absolute",
                top: row * rowHeight,
                left: column * (cardWidth + GRID_GAP),
                width: cardWidth,
                height: CARD_HEIGHT,
              }}
              draggable
              onDragStart={(event) => {
                event.dataTransfer.setData(AMBA_DRAG_TYPE, entry.path);
                event.dataTransfer.effectAllowed = "copyMove";
                onDragStartItem?.(entry.path, event);
              }}
              onClick={(event) => {
                if (event.button !== 0) {
                  return;
                }
                onSelect(entry, event);
              }}
              onDoubleClick={() => onOpen(entry)}
              onContextMenu={(event) => {
                event.preventDefault();
                event.stopPropagation();
                onContextMenuItem?.(entry, event);
              }}
            >
              <div className="thumb-frame">{thumbnailBody(name, thumb)}</div>
              <FileName className="thumb-name" name={name} />
            </button>
          );
        })}
      </div>
    </div>
  );
}
