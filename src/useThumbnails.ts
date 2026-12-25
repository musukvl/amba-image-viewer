import { useEffect, useRef, useState } from "react";
import { errorMessage, loadThumbnail } from "./backend";
import type { FolderEntry, ThumbnailResult } from "./types";

const THUMB_CONCURRENCY = 4;

export function useThumbnails(
  jpegEntries: FolderEntry[],
  previewKeys: Map<string, string>,
  folderView: boolean,
  setOperation: (id: string, message: string | null) => void,
) {
  const [thumbnails, setThumbnails] = useState<Record<string, ThumbnailResult>>({});
  const thumbnailsRef = useRef(thumbnails);
  thumbnailsRef.current = thumbnails;

  useEffect(() => {
    let cancelled = false;
    setThumbnails((current) =>
      Object.fromEntries(
        Object.entries(current).filter(
          ([path, thumb]) => previewKeys.has(path) && thumb.revision === previewKeys.get(path),
        ),
      ),
    );
    async function loadThumbs() {
      if (!folderView) {
        setOperation("thumbnails", null);
        return;
      }
      const pending = jpegEntries.filter((entry) => {
        const thumb = thumbnailsRef.current[entry.path];
        if (!thumb) {
          return true;
        }
        return thumb.revision !== previewKeys.get(entry.path);
      });
      if (pending.length === 0) {
        setOperation("thumbnails", null);
        return;
      }
      setOperation("thumbnails", "loading thumbnails");
      let index = 0;
      const batch: Record<string, ThumbnailResult> = {};
      let flushTimer: number | null = null;
      function flushBatch() {
        flushTimer = null;
        const next = { ...batch };
        for (const key of Object.keys(batch)) {
          delete batch[key];
        }
        if (!cancelled && Object.keys(next).length > 0) {
          setThumbnails((current) => ({ ...current, ...next }));
        }
      }
      function queueThumb(path: string, thumb: ThumbnailResult) {
        batch[path] = thumb;
        if (flushTimer == null) {
          flushTimer = window.setTimeout(flushBatch, 32);
        }
      }
      async function worker() {
        while (!cancelled && index < pending.length) {
          const entry = pending[index];
          index += 1;
          try {
            const thumb = await loadThumbnail(
              entry.displayPath ?? entry.path,
              previewKeys.get(entry.path),
            );
            if (!cancelled) {
              queueThumb(entry.path, {
                ...thumb,
                path: entry.path,
                revision: previewKeys.get(entry.path),
              });
            }
          } catch (err: unknown) {
            if (!cancelled) {
              queueThumb(entry.path, {
                path: entry.path,
                revision: previewKeys.get(entry.path),
                url: null,
                source: "missing",
                error: errorMessage(err),
              });
            }
          }
        }
      }
      await Promise.all(
        Array.from({ length: Math.min(THUMB_CONCURRENCY, pending.length) }, () => worker()),
      );
      if (flushTimer != null) {
        window.clearTimeout(flushTimer);
      }
      flushBatch();
      if (!cancelled) {
        setOperation("thumbnails", null);
      }
    }
    void loadThumbs();
    return () => {
      cancelled = true;
      setOperation("thumbnails", null);
    };
  }, [folderView, jpegEntries, previewKeys, setOperation]);

  return thumbnails;
}
