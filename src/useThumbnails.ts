import { useEffect, useRef, useState } from "react";
import { loadThumbnail } from "./backend";
import { ThumbnailQueue } from "./thumbnailQueue";
import type { FolderEntry, ThumbnailResult } from "./types";

// Keep only small, static previews in the viewport cache, including alpha.
// Run decoding inside ThumbnailQueue so scrolling cannot start unbounded reads.
async function readThumbnail(path: string, revision: string): Promise<ThumbnailResult> {
  const result = await loadThumbnail(path, revision);
  if (result.source !== "original" || !result.url) return result;
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = result.url;
  await image.decode();
  const scale = Math.min(1, 256 / Math.max(image.naturalWidth, image.naturalHeight));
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
) {
  const [queue] = useState(() => new ThumbnailQueue(readThumbnail));
  const cache = useRef(new Map<string, ThumbnailResult>());
  const [thumbnails, setThumbnails] = useState<Record<string, ThumbnailResult>>({});

  useEffect(() => {
    const current = cache.current;
    for (const [path, thumb] of current) {
      if (thumb.revision !== previewKeys.get(path)) current.delete(path);
    }
    const items = (folderView ? visible : []).flatMap(entry => {
      const revision = previewKeys.get(entry.path);
      if (!revision || current.has(entry.path)) return [];
      return [{ path: entry.path, source: entry.displayPath ?? entry.path, revision }];
    });
    let timer: number | undefined;
    function flush() {
      timer = undefined;
      setThumbnails(Object.fromEntries(current));
    }
    flush();
    if (items.length) setOperation("thumbnails", "loading thumbnails");
    queue.update(items, ({ path, revision }, result) => {
      current.set(path, { ...result, path, revision });
      if (current.size > 512) current.delete(current.keys().next().value!);
      timer ??= window.setTimeout(flush, 24);
    }, () => setOperation("thumbnails", null));
    return () => {
      window.clearTimeout(timer);
      queue.clear();
      setOperation("thumbnails", null);
    };
  }, [folderView, visible, previewKeys, queue, setOperation]);

  return thumbnails;
}
