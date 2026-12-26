import { useEffect, useRef, useState } from "react";
import { loadThumbnail } from "./backend";
import { ThumbnailQueue } from "./thumbnailQueue";
import type { FolderEntry, ThumbnailResult } from "./types";

export function useThumbnails(
  visible: FolderEntry[],
  previewKeys: Map<string, string>,
  folderView: boolean,
  setOperation: (id: string, message: string | null) => void,
) {
  const [queue] = useState(() => new ThumbnailQueue(loadThumbnail));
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
