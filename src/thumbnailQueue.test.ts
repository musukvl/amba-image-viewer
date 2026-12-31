import { setImmediate } from "node:timers/promises";
import { expect, it, vi } from "vitest";
import { prioritize, thumbnailPlan, ThumbnailQueue } from "./thumbnailQueue";
import type { FolderEntry, ThumbnailResult } from "./types";

it("replaces queued SMB rows, reuses active previews and starts visible before overscan", async () => {
  const entries = Array.from({ length: 1000 }, (_, i) => ({ path: `smb://nas/share/${i}.jpg` } as FolderEntry));
  const started: string[] = [];
  const release: (() => void)[] = [];
  const queue = new ThumbnailQueue(source => new Promise<ThumbnailResult>(resolve => {
    started.push(source);
    release.push(() => resolve({ path: source, url: "cached", source: "os", error: null }));
  }), 2);
  const items = (list: FolderEntry[]) => list.map(({path}) => ({ source: path, revision: "1", path }));
  const deliver = vi.fn();
  const done = vi.fn();
  queue.update(items(entries), deliver, done);
  const end = prioritize(entries.slice(-10), 8, 10);
  queue.update(items([entries[0], ...end]), deliver, done);
  expect(started).toHaveLength(2);
  release[1]();
  await setImmediate();
  expect(started[2]).toBe(entries[998].path);
  expect(deliver).not.toHaveBeenCalled();
  release[0]();
  await setImmediate();
  expect(started[3]).toBe(entries[999].path);
  expect(deliver).toHaveBeenCalledTimes(1);
  expect(done).not.toHaveBeenCalled();
  queue.clear();
});

it("does not deliver an older in-flight preview after zooming", async () => {
  const small = Promise.withResolvers<ThumbnailResult>();
  const large = Promise.withResolvers<ThumbnailResult>();
  const queue = new ThumbnailQueue((_, __, size) => size === 256 ? small.promise : large.promise);
  const item = { path: "a.jpg", source: "a.jpg", revision: "1" };
  const deliver = vi.fn();
  const done = vi.fn();
  queue.update([{ ...item, size: 256 }], deliver, done);
  queue.update([{ ...item, size: 512 }], deliver, done);
  const result = { path: item.path, url: "large", source: "os", error: null } as const;
  large.resolve(result);
  await setImmediate();
  expect(deliver).toHaveBeenCalledWith({ ...item, size: 512 }, result);
  small.resolve({ ...result, url: "small" });
  await setImmediate();
  expect(deliver).toHaveBeenCalledTimes(1);
  expect(done).toHaveBeenCalledTimes(1);
});

it("shows small SMB previews first and upgrades only visible shots", () => {
  const entries = ["camera.JPG", "edit.ARW.jpg", "ready.jpg", "overscan.jpg"].map(name =>
    ({ path: "smb://nas/share/" + name } as FolderEntry));
  const [camera, edit, ready] = entries;
  const revisions = new Map(entries.map(({path}) => [path, "1"]));
  const cache = new Map([[camera.path, { requested: 256 }], [ready.path, { requested: 1024 }]]);
  const { initial, upgrades } = thumbnailPlan({ entries, visibleCount: 3, size: 1024 }, revisions, cache);
  expect(initial.map(item => [item.path, item.size])).toEqual([[edit.path, 256]]);
  expect(upgrades.map(item => [item.path, item.size])).toEqual([[camera.path, 1024], [edit.path, 1024]]);
});
