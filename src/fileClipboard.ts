import { oneDriveRoot } from "./storage";
import type { TransferSelection } from "./transferController";

type SystemClipboard = {
  read: () => Promise<string[]>;
  write: (paths: string[]) => Promise<void>;
  cut?: {
    write: (paths: string[]) => Promise<void>;
    check: (clear: boolean) => Promise<boolean>;
  };
};

export function createFileClipboard(system: SystemClipboard) {
  let local: TransferSelection | null = null;
  let published: TransferSelection | null = null;
  let pending = Promise.resolve();

  async function clearCut() {
    if (!published) return;
    published = null;
    await system.cut?.check(true).catch(() => false);
  }

  function stage(selection: TransferSelection, onLocalOnly: () => void) {
    local = selection;
    pending = pending.then(async () => {
      if (published) await clearCut();
      if (local !== selection) return;
      // GNOME clipboard owners may stat every source through a busy FUSE mount.
      if (selection.sources.some(oneDriveRoot)) return;
      try {
        if (selection.mode === "cut") {
          if (!system.cut) return;
          await system.cut.write(selection.sources);
          published = selection;
        } else {
          await system.write(selection.sources);
          if (local === selection) local = null;
        }
      } catch {
        if (local === selection) onLocalOnly();
      }
    });
  }

  async function read(): Promise<TransferSelection> {
    await pending;
    const cut = published;
    if (cut && !(await system.cut?.check(false))) {
      if (local === cut) local = null;
      if (published === cut) published = null;
    }
    return local ?? { mode: "copy", sources: await system.read() };
  }

  // Identity distinguishes a paste from a drag, or a newer cut of the same files.
  function completeCut(selection: TransferSelection, retryPaths: string[] | null) {
    if (retryPaths === null || local !== selection || selection.mode !== "cut") return false;
    if (published === selection) pending = pending.then(clearCut);
    local = retryPaths.length ? { mode: "cut", sources: retryPaths } : null;
    return true;
  }

  return { stage, read, completeCut };
}
