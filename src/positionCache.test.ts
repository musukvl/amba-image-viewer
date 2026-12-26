import { describe, expect, it } from "vitest";
import { PositionCache, positionView } from "../electron/position-cache";

const folder = "smb://host/share/Album";
const shot = { path: folder + "/A.jpg", name: "A.jpg", latitude: 59, longitude: 24 };
const pick = { latitude: 0, longitude: 0 };

describe("Set position window cache", () => {
  it("reuses markers while the main map refreshes and respects empty results", () => {
    const cache = new PositionCache();
    cache.startScan(folder, false)([shot]);
    const refresh = cache.startScan(folder, false);
    expect(cache.points(folder, false)).toEqual([shot]);
    expect(cache.view(folder, false, []).center).toEqual(shot);
    refresh([]);
    expect(cache.points(folder, false)).toEqual([]);
    expect(cache.view(folder, false, []).center).toBeUndefined();
  });

  it("keeps a pick across editor opens without replacing an existing photo's GPS", () => {
    const cache = new PositionCache();
    cache.pick(folder, false, pick);
    cache.startScan(folder, false)([shot]);
    expect(cache.view(folder, false, ["unlocated.jpg"]).center).toEqual(pick);
    expect(cache.view(folder, false, [shot.path]).center).toEqual(shot);
    expect(cache.points(folder, false)).toEqual([shot]);
  });

  it("separates hidden entries and case-sensitive share paths", () => {
    const cache = new PositionCache();
    cache.startScan(folder, true)([shot]);
    cache.pick(folder, true, pick);
    expect(cache.points(folder, false)).toEqual([]);
    expect(cache.view(folder, false, []).center).toBeUndefined();
    expect(cache.view(folder.toLowerCase(), true, []).center).toBeUndefined();
  });

  it("uses the first located selection, including late arrivals and inspector data", () => {
    const other = { ...shot, path: "B.jpg", latitude: 40 };
    const paths = ["missing.jpg", shot.path, other.path];
    expect(positionView(paths, [other, shot], pick).selected).toEqual(shot);
    expect(positionView(paths, [other], pick, null, shot).center).toEqual(shot);
    expect(positionView(paths, [], pick).center).toEqual(pick);
    expect(positionView(paths, [other], pick).center).toEqual(other);
  });

  it("uses a folder point before a global fallback and leaves the selection empty", () => {
    const view = positionView(["missing.jpg"], [shot], undefined, pick);
    expect(view.center).toEqual(shot);
    expect(view.selected).toBeUndefined();
    expect(positionView([], [], undefined, pick).center).toEqual(pick);
  });

  it("ignores an older scan that completes after a new scan", () => {
    const cache = new PositionCache();
    const older = cache.startScan(folder, false);
    cache.startScan(folder, false)([shot]);
    expect(older([])).toBe(false);
    expect(cache.points(folder, false)).toEqual([shot]);
  });

  it("evicts old folders without retaining their pending scans", () => {
    const cache = new PositionCache();
    const old = cache.startScan(folder, false);
    for (let i = 0; i < 32; i++) cache.pick(folder + i, false, pick);
    expect(old([shot])).toBe(false);
    expect(cache.points(folder, false)).toEqual([]);
  });
});
