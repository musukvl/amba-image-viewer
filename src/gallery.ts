import { inspectorTarget, previewFile, type FolderIndex } from "./session";
import type { FileMetadata, FolderEntry } from "./types";
import type { GpsScan } from "./useFolderMap";

export type GalleryView = "tiles" | "content";
export type GalleryFilter = {
  filename: string;
  gps: "any" | "with" | "without";
  rating: number | null;
};
export const noFilter: GalleryFilter = { filename: "", gps: "any", rating: null };
export type Summary = Pick<FileMetadata,
  "rating" | "dateTimeOriginal" | "latitude" | "longitude" | "exposureTime" | "fNumber" | "iso">;

export function hasGps({ latitude, longitude }: Pick<Summary, "latitude" | "longitude">) {
  return latitude != null && longitude != null &&
    Math.abs(latitude) <= 90 && Math.abs(longitude) <= 180;
}

export function galleryCandidates(
  shots: FolderEntry[], index: FolderIndex, filter: GalleryFilter, tagged: Set<string>, gpsScan: GpsScan,
) {
  const search = filter.filename.trim().toLowerCase();
  const candidates: FolderEntry[] = [];
  const needGps = new Set<string>();
  for (const shot of shots) {
    const preview = previewFile(shot, index);
    if (search && !preview.name.toLowerCase().includes(search)) continue;
    if (filter.gps !== "any") {
      // The map follows the whole shot. A companion JPEG can have its own GPS.
      if (gpsScan === "failed" || gpsScan === "unavailable" ||
          inspectorTarget(shot, preview.path, index).path !== shot.path) {
        needGps.add(shot.path);
      } else {
        if (!tagged.has(shot.path) && gpsScan === "pending") continue;
        if (tagged.has(shot.path) !== (filter.gps === "with")) continue;
      }
    }
    candidates.push(shot);
  }
  return { candidates, needGps };
}

export function filterSummaries(
  candidates: FolderEntry[], needGps: Set<string>, filter: GalleryFilter,
  summaries: ReadonlyMap<string, Summary | null>,
) {
  let pending = 0;
  let failed = 0;
  const entries = candidates.filter(({ path }) => {
    if (filter.rating == null && !needGps.has(path)) return true;
    const summary = summaries.get(path);
    if (!summary) {
      if (summary === undefined) pending++;
      else failed++;
      return false;
    }
    if (needGps.has(path) && hasGps(summary) !== (filter.gps === "with")) return false;
    return filter.rating == null || Math.round(Number(summary.rating)) === filter.rating;
  });
  return { entries, pending, failed };
}
