import { oneDriveRoot } from "./storage";
import type { TransferSelection } from "./transferController";

type SystemClipboard = {
  read: () => Promise<string[]>;
  write: (paths: string[]) => Promise<void>;
};

export function createFileClipboard(system: SystemClipboard) {
  let local: TransferSelection | null = null;
  let pending = Promise.resolve();

  function stage(selection: TransferSelection, onReady: (scope: "system" | "local") => void) {
    local = selection;
    // GNOME clipboard owners may stat every source through a busy FUSE mount.
    if (selection.mode === "cut" || selection.sources.some(oneDriveRoot)) {
      onReady("local");
      return;
    }

    pending = pending.then(async () => {
      if (local !== selection) return;
      try {
        await system.write(selection.sources);
      } catch {
        if (local === selection) onReady("local");
        return;
      }
      if (local !== selection) return;
      local = null;
      onReady("system");
    });
  }

  async function read(): Promise<TransferSelection> {
    await pending;
    return local ?? { mode: "copy", sources: await system.read() };
  }

  // Identity distinguishes a paste from a drag, or a newer cut of the same files.
  function completeCut(selection: TransferSelection, retryPaths: string[] | null) {
    if (retryPaths === null || local !== selection || selection.mode !== "cut") return false;
    local = retryPaths.length ? { mode: "cut", sources: retryPaths } : null;
    return true;
  }

  return { stage, read, completeCut };
}
