import { useEffect, useMemo, useState } from "react";
import { readMetadata } from "./backend";
import { filterSummaries, galleryCandidates, hasGps, noFilter, type GalleryView, type Summary } from "./gallery";
import { inspectorTarget, metadataRevision, previewFile, type FolderIndex } from "./session";
import { ViewportQueue } from "./thumbnailQueue";
import type { FolderEntry, GeoPoint } from "./types";
import type { GpsScan } from "./useFolderMap";

async function readSummary(path: string): Promise<Summary> {
  const { rating, dateTimeOriginal, latitude, longitude, exposureTime, fNumber, iso } = await readMetadata(path);
  return { rating, dateTimeOriginal, latitude, longitude, exposureTime, fNumber, iso };
}

const empty = new Map<string, Summary | null>();

function useSummaries(index: FolderIndex, visible: FolderEntry[], scan: FolderEntry[]) {
  const [queue] = useState(() => new ViewportQueue<Summary | null>(readSummary, () => null, 3));
  const [snapshot, setSnapshot] = useState({ index, items: empty });
  // Keep the work list independent of published batches, even during a full rating scan.
  const cache = useMemo(() => new Map<string, Summary | null>(), [index]);

  useEffect(() => {
    const wanted = new Set([...visible, ...scan]);
    const work = [];
    for (const entry of wanted) {
      if (cache.has(entry.path) || !index.cards.has(entry.path)) continue;
      const source = inspectorTarget(entry, previewFile(entry, index).path, index);
      work.push({ path: entry.path, source: source.path, revision: metadataRevision(source, index) });
    }
    let timer: number | undefined;
    function flush() {
      window.clearTimeout(timer);
      timer = undefined;
      setSnapshot(current => current.index === index && current.items.size === cache.size
        ? current : { index, items: new Map(cache) });
    }
    queue.update(work, ({ path }, summary) => {
      cache.set(path, summary);
      timer ??= window.setTimeout(flush, 75);
    }, flush);
    return () => {
      window.clearTimeout(timer);
      queue.clear();
    };
  }, [index, visible, scan, queue, cache]);
  return snapshot.index === index ? snapshot.items : empty;
}

const noEntries: FolderEntry[] = [];

export function useGallery(
  folder: string, shots: FolderEntry[], index: FolderIndex, visible: FolderEntry[], folderView: boolean,
  points: GeoPoint[], gpsScan: GpsScan,
) {
  const [view, setView] = useState<GalleryView>("tiles");
  const [filter, setFilter] = useState(noFilter);
  const [expanded, setExpanded] = useState(false);
  useEffect(() => {
    setFilter(noFilter);
    setExpanded(false);
  }, [folder]);

  const active = Boolean(filter.filename.trim() || filter.gps !== "any" || filter.rating != null);
  const { candidates, needGps } = useMemo(() => {
    if (!active) return { candidates: shots, needGps: new Set<string>() };
    const tagged = new Set(points.filter(hasGps).map(point => point.path));
    return galleryCandidates(shots, index, filter, tagged, gpsScan);
  }, [active, shots, index, filter, points, gpsScan]);
  const scan = useMemo(() => {
    if (filter.rating != null) return candidates;
    return needGps.size ? candidates.filter(entry => needGps.has(entry.path)) : noEntries;
  }, [candidates, filter.rating, needGps]);
  const loadVisible = folderView && view === "content" && filter.rating == null;
  const summaries = useSummaries(index, loadVisible ? visible : noEntries, scan);
  const result = useMemo(() => scan.length
    ? filterSummaries(candidates, needGps, filter, summaries)
    : { entries: candidates, pending: 0, failed: 0 },
  [candidates, filter, needGps, scan, summaries]);
  const loading = result.pending > 0 || (filter.gps !== "any" && gpsScan === "pending" && shots.length > 0);
  return { view, setView, filter, setFilter, expanded, setExpanded, active, summaries, loading, ...result };
}
