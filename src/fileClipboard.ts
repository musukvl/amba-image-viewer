import { oneDriveRoot } from "./storage";
import type { TransferChildren, TransferSelection } from "./transferController";

type SystemClipboard = {
  read: () => Promise<{ sources: string[]; cutSequence: number | null }>;
  write: (paths: string[], children: TransferChildren) => Promise<void>;
  cut?: {
    write: (paths: string[], children: TransferChildren) => Promise<number>;
    check: (sequence: number, clear: boolean) => Promise<boolean>;
  };
};

export function createFileClipboard(system: SystemClipboard) {
  let local: TransferSelection | null = null;
  let cutSequence: number | null = null;
  let pending = Promise.resolve();
  let published: { files: Set<string>; selection: TransferSelection } | null = null;

  async function retireCut() {
    const sequence = cutSequence;
    cutSequence = null;
    if (sequence === null || !system.cut) return true;
    return system.cut.check(sequence, true).catch(() => false);
  }

  function stage(selection: TransferSelection, onReady: (scope: "system" | "local") => void) {
    local = selection;
    published = null;
    pending = pending.then(async () => {
      if (local !== selection) return;
      // GNOME clipboard owners may stat every source through a busy FUSE mount.
      const localOnly = selection.sources.some(oneDriveRoot) || (selection.mode === "cut" && !system.cut);
      const children = selection.children ?? {};
      let scope: "system" | "local" = "system";
      try {
        if (localOnly) {
          scope = "local";
        } else if (selection.mode === "cut" && system.cut) {
          cutSequence = await system.cut.write(selection.sources, children);
        } else {
          await system.write(selection.sources, children);
          cutSequence = null;
        }
      } catch {
        scope = "local";
      }
      if (scope === "local") await retireCut();
      if (local !== selection) return;
      if (scope === "system" && selection.mode === "copy") {
        // Keep one conflict decision per copied subtree while the OS still
        // holds exactly these paths. Other applications may reorder them.
        const files = new Set([...selection.sources, ...Object.values(children).flat()]);
        published = { files, selection };
        local = null;
      }
      onReady(scope);
    });
  }

  async function read(): Promise<TransferSelection> {
    const staged = pending;
    await staged;
    if (staged !== pending) return read();
    if (local && cutSequence !== null && system.cut) {
      const current = await system.cut.check(cutSequence, false);
      if (staged !== pending) return read();
      if (!current) {
        local = null;
        cutSequence = null;
      }
    }
    if (local) return local;
    const snapshot = await system.read();
    if (staged !== pending) return read();
    if (local) return local;
    if (snapshot.cutSequence !== null && system.cut) {
      published = null;
      cutSequence = snapshot.cutSequence;
      local = { mode: "cut", sources: snapshot.sources, children: {} };
      return local;
    }
    if (published) {
      const { files, selection } = published;
      if (files.size === new Set(snapshot.sources).size && snapshot.sources.every(path => files.has(path))) {
        return selection;
      }
      published = null;
    }
    return { mode: "copy", sources: snapshot.sources, children: {} };
  }

  // A system cut may have been cancelled while Amba was asking about conflicts.
  async function isCurrentCut(selection: TransferSelection) {
    if (local !== selection) return false;
    if (cutSequence === null || !system.cut) return true;
    return await system.cut.check(cutSequence, false) && local === selection;
  }

  // Identity distinguishes a paste from a drag, or a newer cut of the same files.
  async function completeCut(selection: TransferSelection, retryPaths: string[] | null) {
    if (retryPaths === null || local !== selection || selection.mode !== "cut") return false;
    const current = await retireCut();
    if (local !== selection) return false;
    if (!current) {
      local = null;
      return false;
    }
    local = retryPaths.length ? { ...selection, sources: retryPaths } : null;
    return true;
  }

  return { stage, read, completeCut, isCurrentCut };
}
