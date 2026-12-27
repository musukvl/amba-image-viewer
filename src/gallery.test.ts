import { describe, expect, it } from "vitest";
import { filterSummaries, galleryCandidates, noFilter, type Summary } from "./gallery";
import { indexFolder } from "./session";
import { actionsFor } from "./storage";
import { initialGpsScan } from "./useFolderMap";
import type { FolderEntry } from "./types";

function jpeg(name: string): FolderEntry {
  return {
    name, path: "/photos/" + name, size: 12, isDir: false, isHidden: false,
    isJpeg: true, createdMs: null, modifiedMs: null,
  };
}

const preview = jpeg("Lake.ARW.jpg");
const raw = { ...jpeg("Lake.ARW"), isJpeg: false, isArw: true };
const tagged = jpeg("Lake.jpg");
const plain = jpeg("River.jpg");
const pair = {
  ...raw, isPhotoshot: true, isJpeg: true, displayPath: preview.path,
  members: [raw.path, preview.path],
};
const shots = [pair, tagged, plain];
const index = indexFolder({
  path: "/photos", entries: [raw, preview, tagged, plain], shots,
  itemCount: 4, shotCount: 3, jpegCount: 3,
});
const locations = new Set([tagged.path, pair.path]);
const unrated: Summary = {
  rating: null, latitude: null, longitude: null, dateTimeOriginal: null,
  exposureTime: null, fNumber: null, iso: null,
};

describe("Gallery filters", () => {
  it("combines the displayed filename, GPS and exact rating in folder order", () => {
    const filter = { filename: " LAKE ", gps: "with", rating: 3 } as const;
    const { candidates, needGps } = galleryCandidates(shots, index, filter, locations, "complete");
    const rated = { ...unrated, rating: "3" };
    const summaries = new Map([[tagged.path, rated], [pair.path, rated]]);
    expect(filterSummaries(candidates, needGps, filter, summaries).entries).toEqual([tagged]);
    summaries.set(pair.path, { ...rated, latitude: 0, longitude: 0 });
    expect(filterSummaries(candidates, needGps, filter, summaries).entries).toEqual([pair, tagged]);
    expect(filterSummaries(candidates, needGps, { ...filter, rating: 2 }, summaries).entries).toEqual([]);
    expect(galleryCandidates(shots, index, { ...filter, filename: "arw.jpg" }, locations, "complete")
      .candidates).toEqual([pair]);
  });

  it("waits for the map scan before treating unseen photos as untagged", () => {
    const filter = { ...noFilter, gps: "without" } as const;
    expect(galleryCandidates(shots, index, filter, locations, "pending").candidates).toEqual([pair]);
    const { candidates, needGps } = galleryCandidates(shots, index, filter, locations, "complete");
    expect(filterSummaries(candidates, needGps, filter, new Map()).entries).toEqual([plain]);
    expect(filterSummaries(candidates, needGps, filter, new Map([[pair.path, unrated]])).entries)
      .toEqual([pair, plain]);
    expect(galleryCandidates(shots, index, filter, locations, "failed").needGps.size).toBe(3);
  });

  it("reads individual JPEG summaries when Windows MTP has no folder GPS scan", () => {
    const path = "device://phone/DCIM";
    const capabilities = actionsFor(path);
    const entries = ["tagged.jpg", "plain.jpg", "broken.jpg"].map(name => ({
      ...jpeg(name), path: path + "/" + name,
    }));
    const folder = {
      path, entries, shots: entries, itemCount: 3, jpegCount: 3, shotCount: 3,
      location: { provider: "portable" as const, identity: path, displayPath: path,
        parent: "device://phone", revision: "a", capabilities, children: capabilities },
    };
    const scan = initialGpsScan(folder);
    expect(scan).toBe("unavailable");
    expect(initialGpsScan({ ...folder, geo: { points: [], needsScan: true } })).toBe("pending");
    const device = indexFolder(folder);
    const [located, untagged, broken] = entries;
    const summaries = new Map<string, Summary | null>([
      [located.path, { ...unrated, latitude: 0, longitude: 30 }],
      [untagged.path, unrated], [broken.path, null],
    ]);
    for (const gps of ["with", "without"] as const) {
      const filter = { ...noFilter, gps };
      const { candidates, needGps } = galleryCandidates(entries, device, filter, new Set(), scan);
      expect(filterSummaries(candidates, needGps, filter, new Map()))
        .toEqual({ entries: [], pending: 3, failed: 0 });
      expect(filterSummaries(candidates, needGps, filter, summaries))
        .toEqual({ entries: [gps === "with" ? located : untagged], pending: 0, failed: 1 });
    }
  });

  it("distinguishes unrated photos from pending and unreadable metadata", () => {
    const filter = { ...noFilter, rating: 0 };
    const summaries = new Map([[tagged.path, null], [plain.path, unrated]]);
    expect(filterSummaries(shots, new Set(), filter, summaries))
      .toEqual({ entries: [plain], pending: 1, failed: 1 });
    summaries.set(pair.path, { ...unrated, rating: "0" });
    expect(filterSummaries(shots, new Set(), filter, summaries).entries).toEqual([pair, plain]);
  });
});

it("does not start a folder-wide OneDrive scan on navigation", () => {
  const capabilities = actionsFor("onedrive://user@example.com/OneDrive");
  const folder = {
    path: "/run/user/5/gvfs/onedrive:host=example.com,user=user/OneDrive",
    entries: [], shots: [], itemCount: 0, shotCount: 0, jpegCount: 0,
    location: { provider: "onedrive" as const, displayPath: "", identity: "", parent: "",
      revision: "a", capabilities, children: capabilities },
  };
  expect(initialGpsScan({ ...folder, geo: { points: [], needsScan: true } })).toBe("unavailable");
  expect(initialGpsScan({ ...folder, geo: { points: [], needsScan: false } })).toBe("complete");
});
