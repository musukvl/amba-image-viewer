import { useEffect, useRef, useState } from "react";
import { loadThumbnail } from "./backend";
import { thumbnailPlan, ThumbnailQueue, type ThumbnailViewport } from "./thumbnailQueue";
import type { ThumbnailResult } from "./types";

// Keep only small, static previews in the viewport cache, including alpha.
// Run decoding inside ThumbnailQueue so scrolling cannot start unbounded reads.
async function readThumbnail(path: string, revision: string, size?: number): Promise<ThumbnailResult> {
  const result = await loadThumbnail(path, revision, size);
  if (!result.url || (result.source !== "original" && (size ?? 0) <= 256)) return result;
  // Decode upgrades before publishing the new URL so the smaller image stays
  // on screen throughout the read, including when a network request fails.
  const image = new Image();
  if (result.source === "original") image.crossOrigin = "anonymous";
  image.src = result.url;
  await image.decode();
  if (result.source !== "original") return result;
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
  viewport: ThumbnailViewport,
  previewKeys: Map<string, string>,
  folderView: boolean,
  setOperation: (id: string, message: string | null) => void,
) {
  const [queue] = useState(() => new ThumbnailQueue(readThumbnail));
  const cache = useRef(new Map<string, ThumbnailResult & { requested: number }>());
  const [thumbnails, setThumbnails] = useState<Record<string, ThumbnailResult>>({});

  useEffect(() => {
    const current = cache.current;
    for (const [path, thumb] of current) {
      if (thumb.revision !== previewKeys.get(path)) current.delete(path);
    }
    const pinned = new Set(viewport.entries.map(entry => entry.path));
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
    if (!folderView) return;
    const { initial, upgrades } = thumbnailPlan(viewport, previewKeys, current);
    if (!initial.length && !upgrades.length) return;
    setOperation("thumbnails", "loading thumbnails");
    const deliver: Parameters<ThumbnailQueue["update"]>[1] = ({ path, revision, size }, result) => {
      // A failed upgrade must not mark the small preview as high resolution.
      if (!result.url && current.get(path)?.url) return;
      current.set(path, { ...result, path, revision, requested: size ?? 0 });
      timer ??= window.setTimeout(flush, 24);
    };
    const done = () => setOperation("thumbnails", null);
    let upgradeTimer: number | undefined;
    queue.update(initial, deliver, () => {
      if (!upgrades.length) return done();
      // Coalesce wheel ticks before starting expensive reads on SMB.
      upgradeTimer = window.setTimeout(() => queue.update(upgrades, deliver, done), 150);
    });
    return () => {
      window.clearTimeout(upgradeTimer);
      window.clearTimeout(timer);
      queue.clear();
      setOperation("thumbnails", null);
    };
  }, [folderView, viewport, previewKeys, queue, setOperation]);

  return thumbnails;
}
