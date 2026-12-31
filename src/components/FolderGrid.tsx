import { useEffect, useLayoutEffect, useMemo, useRef, useState, type DragEvent, type MouseEvent } from "react";
import { prioritize, type ThumbnailViewport } from "../thumbnailQueue";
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
  onVisible: (viewport: ThumbnailViewport) => void;
  zoom: number;
  onZoom: (zoom: number) => void;
  selectedPaths: Set<string>;
  previewKeys: Map<string, string>;
  thumbnails: Record<string, ThumbnailResult | undefined>;
  onSelect: (entry: FolderEntry, event: MouseEvent) => void;
  onOpen: (entry: FolderEntry) => void;
  onContextMenuItem?: (entry: FolderEntry, event: MouseEvent) => void;
  onDragStartItem?: (path: string, event: DragEvent<HTMLElement>) => void;
};

const PREVIEW_WIDTHS = [112, 160, 200, 240, 320, 400, 512, 640, 800, 960];
export const DEFAULT_GRID_ZOOM = PREVIEW_WIDTHS.indexOf(240);
const CAMERA_ASPECT_RATIO = 3 / 2;
const GRID_GAP = 10;
const CONTENT_HEIGHT = 124;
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
  zoom,
  onZoom,
  selectedPaths,
  thumbnails,
  previewKeys,
  onSelect,
  onOpen,
  onContextMenuItem,
  onDragStartItem,
}: FolderGridProps) {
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
  }, [entries.length]);

  const content = view === "content";
  const width = PREVIEW_WIDTHS[zoom];
  const frameHeight = Math.round(width / CAMERA_ASPECT_RATIO);
  const cardHeight = content ? CONTENT_HEIGHT : frameHeight + 38;
  const gap = content ? 2 : GRID_GAP;
  const columns = content ? 1 : Math.max(1, Math.floor((viewport.width + gap) / (width + 14 + gap)));
  const cardWidth = (viewport.width - gap * (columns - 1)) / columns;
  const rowHeight = cardHeight + gap;
  const size = content ? undefined : width <= 256 ? 256 : width <= 512 ? 512 : 1024;
  const anchor = useRef<{ index: number; fraction: number; y: number } | null>(null);

  useLayoutEffect(() => {
    const scroller = scrollerRef.current;
    if (!scroller || content) return;
    let delta = 0;
    function wheel(event: WheelEvent) {
      if (!event.ctrlKey || !event.deltaY) return;
      event.preventDefault();
      delta += event.deltaY * (event.deltaMode === 0 ? 1 : 40);
      if (Math.abs(delta) < 30) return;
      const next = Math.max(0, Math.min(PREVIEW_WIDTHS.length - 1, zoom - Math.sign(delta)));
      delta = 0;
      if (next === zoom || !scroller) return;
      const rect = scroller.getBoundingClientRect();
      const y = event.clientY - rect.top;
      const row = (scroller.scrollTop + y) / rowHeight;
      const column = Math.floor((event.clientX - rect.left) / (cardWidth + gap));
      anchor.current = {
        index: Math.min(entries.length - 1, Math.floor(row) * columns + column),
        fraction: row % 1, y,
      };
      onZoom(next);
    }
    scroller.addEventListener("wheel", wheel, { passive: false });
    return () => scroller.removeEventListener("wheel", wheel);
  }, [cardWidth, columns, content, entries.length, gap, onZoom, rowHeight, zoom]);

  const rowCount = Math.ceil(entries.length / columns);
  const startRow = Math.max(0, Math.floor(viewport.scrollTop / rowHeight) - OVERSCAN_ROWS);
  const visibleRows =
    Math.ceil(Math.max(viewport.height, rowHeight) / rowHeight) + OVERSCAN_ROWS * 2;
  const endRow = Math.min(rowCount, startRow + visibleRows);
  const startIndex = startRow * columns;
  const endIndex = Math.min(entries.length, endRow * columns);
  const visible = useMemo(() => entries.slice(startIndex, endIndex), [entries, startIndex, endIndex]);
  useEffect(() => {
    if (!viewport.width) return;
    const first = (Math.floor(viewport.scrollTop / rowHeight) - startRow) * columns;
    const last = (Math.ceil((viewport.scrollTop + viewport.height) / rowHeight) - startRow) * columns;
    onVisible({
      entries: prioritize(visible, first, last),
      visibleCount: visible.slice(first, last).length,
      size,
    });
  }, [columns, onVisible, rowHeight, size, startRow, viewport, visible]);

  useLayoutEffect(() => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    // A zoom changes the row layout even when the selection hasn't moved.
    if (anchor.current) {
      const { index, fraction, y } = anchor.current;
      anchor.current = null;
      const top = Math.floor(index / columns) * rowHeight;
      const anchored = top + fraction * rowHeight - y;
      // Keep the entire shot visible when the new row fits in the pane.
      const bottomAligned = top + cardHeight - scroller.clientHeight;
      scroller.scrollTop = bottomAligned <= top
        ? Math.max(bottomAligned, Math.min(top, anchored))
        : anchored;
      const scrollTop = scroller.scrollTop;
      setViewport(previous => ({ ...previous, scrollTop }));
      return;
    }
    if (selectedPaths.size !== 1) {
      return;
    }
    const selectedPath = [...selectedPaths][0];
    const index = entries.findIndex((entry) => entry.path === selectedPath);
    if (index < 0) {
      return;
    }
    const row = Math.floor(index / columns);
    const top = row * rowHeight;
    const bottom = top + cardHeight;
    if (top < scroller.scrollTop) {
      scroller.scrollTop = top;
    } else if (bottom > scroller.scrollTop + scroller.clientHeight) {
      scroller.scrollTop = bottom - scroller.clientHeight;
    }
  }, [cardHeight, columns, entries, rowHeight, selectedPaths]);

  if (entries.length === 0) {
    return <p className="placeholder">{emptyMessage}</p>;
  }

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
                height: cardHeight,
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
                  <div className="thumb-frame" style={{ height: frameHeight, maxWidth: width }}>
                    {thumbnailBody(name, thumb)}
                  </div>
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
