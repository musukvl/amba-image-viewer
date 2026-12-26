import { useEffect, useMemo, useRef, useState, type DragEvent, type MouseEvent } from "react";
import { prioritize } from "../thumbnailQueue";
import { AMBA_DRAG_TYPE } from "../format";
import { FileName } from "./FileName";
import { PhotoSummary } from "./MetadataPanel";
import type { GalleryView, Summary } from "../gallery";
import type { FolderEntry, ThumbnailResult } from "../types";

type FolderGridProps = {
  view: GalleryView;
  summaries: ReadonlyMap<string, Summary | null>;
  emptyMessage: string;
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
  view,
  summaries,
  emptyMessage,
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

  const content = view === "content";
  const columns = content ? 1 : Math.max(
    1,
    Math.floor(
      (Math.max(viewport.width, MIN_CARD_WIDTH) + GRID_GAP) / (MIN_CARD_WIDTH + GRID_GAP),
    ),
  );
  const gap = content ? 2 : GRID_GAP;
  const rowHeight = CARD_HEIGHT + gap;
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
    return <p className="placeholder">{emptyMessage}</p>;
  }

  const cardWidth = (Math.max(viewport.width, MIN_CARD_WIDTH) - gap * (columns - 1)) / columns;
  const Card = content ? "div" : "button";

  return (
    <div className="folder-grid" ref={scrollerRef}>
      <div
        className="folder-grid-sizer"
        style={{ height: Math.max(rowCount * rowHeight - gap, 0) }}
      >
        {visible.map((entry, offset) => {
          const index = startIndex + offset;
          const row = Math.floor(index / columns);
          const column = index % columns;
          const cached = thumbnails[entry.path];
          const thumb = cached?.revision === previewKeys.get(entry.path) ? cached : undefined;
          const selected = selectedPaths.has(entry.path);
          const name = previewName(entry);
          const summary = summaries.get(entry.path);
          return (
            <Card
              key={entry.path}
              type={content ? undefined : "button"}
              className={`thumb-card${content ? " content-row" : ""}${selected ? " selected" : ""}`}
              style={{
                position: "absolute",
                top: row * rowHeight,
                left: column * (cardWidth + gap),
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
                if (event.button !== 0 || (event.target as Element).closest("a")) {
                  return;
                }
                onSelect(entry, event);
              }}
              onDoubleClick={event => {
                if (!(event.target as Element).closest("a")) onOpen(entry);
              }}
              onContextMenu={(event) => {
                event.preventDefault();
                event.stopPropagation();
                onContextMenuItem?.(entry, event);
              }}
            >
              {content ? (
                <>
                  <button type="button" className="thumb-frame" aria-label={name} aria-pressed={selected}>
                    {thumbnailBody(name, thumb)}
                  </button>
                  <div className="content-details">
                    <FileName className="thumb-name" name={name} />
                    {summary ? (
                      <dl className="meta-list"><PhotoSummary metadata={summary} /></dl>
                    ) : (
                      <span className="placeholder">{summary === null ? "Metadata unavailable" : "Reading metadata…"}</span>
                    )}
                  </div>
                </>
              ) : (
                <>
                  <div className="thumb-frame">{thumbnailBody(name, thumb)}</div>
                  <FileName className="thumb-name" name={name} />
                </>
              )}
            </Card>
          );
        })}
      </div>
    </div>
  );
}
