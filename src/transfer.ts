import { previewConflicts } from "./backend";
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

export const detectConflicts = previewConflicts;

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

export type { ConflictChoice };
