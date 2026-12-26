import { expect, it, vi } from "vitest";
import { prioritize, ThumbnailQueue } from "./thumbnailQueue";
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
  await vi.waitFor(() => expect(started[2]).toBe(entries[998].path));
  expect(deliver).not.toHaveBeenCalled();
  release[0]();
  await vi.waitFor(() => expect(started[3]).toBe(entries[999].path));
  expect(deliver).toHaveBeenCalledTimes(1);
  queue.clear();
});
