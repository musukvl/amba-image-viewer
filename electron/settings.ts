import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import path from "node:path";
import { paneWidth } from "./pane-limits.js";

function width(value: unknown, fallback: number) {
  return typeof value === "number" && Number.isFinite(value)
    ? paneWidth(value)
    : fallback;
}

function sanitize(input: unknown) {
  const data = input as { lastFolder?: unknown; paneSizes?: Record<string, unknown> } | null;
  return {
    lastFolder:
      typeof data?.lastFolder === "string" && data.lastFolder.trim() ? data.lastFolder : null,
    paneSizes: {
      fileTreeWidth: width(data?.paneSizes?.fileTreeWidth, 240),
      infoPanelWidth: width(data?.paneSizes?.infoPanelWidth, 300),
    },
  };
}

// Preserve the location and schema used by earlier Rust releases.
export function shellSettings(appData: string, override = process.env.AMBA_CONFIG_DIR) {
  const dir = override?.trim() ? override : path.join(appData, "com.amba.imageviewer");
  const file = path.join(dir, "ui-state.json");
  let pending = Promise.resolve();
  return {
    async load() {
      await pending;
      try {
        return sanitize(JSON.parse(await readFile(file, "utf8")));
      } catch (error) {
        if (
          error instanceof SyntaxError ||
          (error as NodeJS.ErrnoException).code === "ENOENT"
        ) {
          return sanitize(null);
        }
        throw error;
      }
    },
    save(input: unknown) {
      const json = JSON.stringify(sanitize(input), null, 2);
      const write = pending.then(async () => {
        await mkdir(dir, { recursive: true });
        const tmp = `${file}.${process.pid}.tmp`;
        await writeFile(tmp, json, { mode: 0o600 });
        await rename(tmp, file);
      });
      // Report errors to this caller while keeping the next save usable.
      pending = write.catch(() => {});
      return write;
    },
  };
}
