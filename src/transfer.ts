import { listDir, previewConflicts } from "./backend";
import { parentPath } from "./format";
import type { ConflictChoice } from "./types";

export function fileName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function nextUntitledName(existing: string[]): string {
  const names = new Set(existing.map((name) => name.toLowerCase()));
  if (!names.has("untitled folder")) {
    return "Untitled Folder";
  }
  for (let index = 2; index < 10_000; index += 1) {
    const candidate = `Untitled Folder ${index}`;
    if (!names.has(candidate.toLowerCase())) {
      return candidate;
    }
  }
  return `Untitled Folder ${Date.now()}`;
}

export async function detectConflicts(sources: string[], destDir: string): Promise<string[]> {
  try {
    return await previewConflicts(sources, destDir);
  } catch {
    const destEntries = await listDir(destDir, true);
    const names = new Set(destEntries.map((entry) => entry.name));
    return sources.filter((source) => {
      const name = fileName(source);
      const destPath =
        destDir.endsWith("/") || destDir.endsWith("\\")
          ? `${destDir}${name}`
          : `${destDir}/${name}`;
      return names.has(name) && source !== destPath && parentPath(source) !== destDir;
    });
  }
}

export function transferSummary(
  mode: "copy" | "cut",
  moved: number,
  skipped: number,
): string {
  const verb = mode === "copy" ? "Copied" : "Moved";
  let message = `${verb} ${moved} ${moved === 1 ? "item" : "items"}`;
  if (skipped > 0) {
    message += `, skipped ${skipped}`;
  }
  return message;
}

export function transferWasSkipped(message: string): boolean {
  return message.toLowerCase().includes("skipped");
}

export type { ConflictChoice };
