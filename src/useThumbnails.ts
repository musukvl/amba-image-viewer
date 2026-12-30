import { useEffect, useRef, useState } from "react";
import { loadThumbnail } from "./backend";
import { ThumbnailQueue } from "./thumbnailQueue";
import type { FolderEntry, ThumbnailResult } from "./types";

// Keep only small, static previews in the viewport cache, including alpha.
// Run decoding inside ThumbnailQueue so scrolling cannot start unbounded reads.
async function readThumbnail(path: string, revision: string, size?: number): Promise<ThumbnailResult> {
  const result = await loadThumbnail(path, revision, size);
  if (result.source !== "original" || !result.url) return result;
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = result.url;
  await image.decode();
  const scale = Math.min(1, (size ?? 256) / Math.max(image.naturalWidth, image.naturalHeight));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
  canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Cannot create thumbnail");
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  return { ...result, url: canvas.toDataURL(), source: "generated" };
}

export function useThumbnails(
  visible: FolderEntry[],
  previewKeys: Map<string, string>,
  folderView: boolean,
  setOperation: (id: string, message: string | null) => void,
  size?: number,
) {
  const [queue] = useState(() => new ThumbnailQueue(readThumbnail));
  const cache = useRef(new Map<string, ThumbnailResult & { requested: number }>());
  const [thumbnails, setThumbnails] = useState<Record<string, ThumbnailResult>>({});

  useEffect(() => {
    const current = cache.current;
    for (const [path, thumb] of current) {
      if (thumb.revision !== previewKeys.get(path)) current.delete(path);
    }
    const items = (folderView ? visible : []).flatMap(entry => {
      const revision = previewKeys.get(entry.path);
      if (!revision || (current.get(entry.path)?.requested ?? -1) >= (size ?? 0)) return [];
      return [{ path: entry.path, source: entry.displayPath ?? entry.path, revision, size }];
    });
    const pinned = new Set(visible.map(entry => entry.path));
    let timer: number | undefined;
    function flush() {
      timer = undefined;
      // Account for mixed zoom levels. Never evict a visible preview while upgrading it.
      const cost = (size: number) => (Math.max(256, size) / 256) ** 2;
      let budget = 512;
      for (const thumb of current.values()) budget -= cost(thumb.requested);
      for (const [path, thumb] of current) {
        if (budget >= 0) break;
        if (pinned.has(path)) continue;
        current.delete(path);
        budget += cost(thumb.requested);
      }
      setThumbnails(Object.fromEntries(current));
    }
    flush();
    if (items.length) setOperation("thumbnails", "loading thumbnails");
    queue.update(items, ({ path, revision }, result) => {
      const previous = current.get(path);
      const best = !result.url && previous?.url ? previous : result;
      current.set(path, { ...best, path, revision, requested: size ?? 0 });
      timer ??= window.setTimeout(flush, 24);
    }, () => setOperation("thumbnails", null));
    return () => {
      window.clearTimeout(timer);
      queue.clear();
      setOperation("thumbnails", null);
    };
  }, [folderView, visible, previewKeys, queue, setOperation, size]);

  return thumbnails;
}
