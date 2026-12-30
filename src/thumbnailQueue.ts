import type { FolderEntry, ThumbnailResult } from "./types";

type Work = { path: string; revision: string; source: string; size?: number };
type Read<T> = (source: string, revision: string, size?: number) => Promise<T>;

export type ThumbnailViewport = {
  entries: FolderEntry[];
  visibleCount: number;
  size?: number;
};

export function thumbnailPlan(
  { entries, visibleCount, size }: ThumbnailViewport,
  revisions: ReadonlyMap<string, string>,
  cache: ReadonlyMap<string, { requested: number }>,
) {
  const initial: Work[] = [];
  const upgrades: Work[] = [];
  entries.forEach((entry, index) => {
    const path = entry.path;
    const source = entry.displayPath ?? path;
    const revision = revisions.get(path);
    const cached = cache.get(path)?.requested ?? -1;
    if (!revision || cached >= (size ?? 0)) return;
    if (size && size > 256 && /^smb:\/\//i.test(source)) {
      // Upgrading may transfer the full original. Skip overscan and show a
      // cached or embedded preview first when scrolling into a new row.
      if (index >= visibleCount) return;
      if (cached < 0) initial.push({ path, source, revision, size: 256 });
      upgrades.push({ path, source, revision, size });
    } else {
      initial.push({ path, source, revision, size });
    }
  });
  return { initial, upgrades };
}

export function prioritize(entries: FolderEntry[], first: number, last: number) {
  return [...entries.slice(first, last), ...entries.slice(0, first), ...entries.slice(last)];
}

// Each viewport replaces the waiting list. Already running reads retain their
// slots, including across rapid scrolls and folder changes.
export class ViewportQueue<T> {
  private active = new Map<string, Promise<T>>();
  private waiting = new Map<string, Work[]>();
  private wanted = new Map<string, Work[]>();
  private deliver?: (item: Work, result: T) => void;
  private done?: () => void;

  constructor(private read: Read<T>, private failure: (item: Work, error: unknown) => T, private limit = 4) {}

  update(items: Work[], deliver: (item: Work, result: T) => void, done: () => void) {
    this.deliver = deliver;
    this.done = done;
    this.wanted.clear();
    this.waiting.clear();
    for (const item of items) {
      const key = JSON.stringify([item.source, item.revision, item.size]);
      const group = this.wanted.get(key) ?? [];
      group.push(item);
      this.wanted.set(key, group);
      if (!this.active.has(key)) this.waiting.set(key, group);
    }
    this.pump();
  }

  clear() {
    this.waiting.clear();
    this.wanted.clear();
    this.done = this.deliver = undefined;
  }

  private pump() {
    for (const [key, [item]] of this.waiting) {
      if (this.active.size >= this.limit) break;
      this.waiting.delete(key);
      const read = this.read(item.source, item.revision, item.size);
      this.active.set(key, read);
      void read.catch(err => this.failure(item, err)).then(result => {
        this.active.delete(key);
        for (const work of this.wanted.get(key) ?? []) this.deliver?.(work, result);
        this.wanted.delete(key);
        this.pump();
      });
    }
    if (!this.wanted.size) {
      // Late results from a previous viewport must not start a second upgrade pass.
      const done = this.done;
      this.done = undefined;
      done?.();
    }
  }
}

export class ThumbnailQueue extends ViewportQueue<ThumbnailResult> {
  constructor(read: Read<ThumbnailResult>, limit = 4) {
    super(read, (item, error) => ({
      path: item.path, url: null, source: "missing", error: String(error),
    }), limit);
  }
}
