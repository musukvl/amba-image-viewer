import { formatPath } from "./format";
import type { TransferResult } from "./transferController";

export function fileName(path: string): string {
  const parts = formatPath(path).split(/[\\/]/);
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

function transferSummary(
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

export function transferNotice(
  mode: "copy" | "cut",
  { outcomes, cancelled, retryPaths }: TransferResult,
  updatedCut: boolean,
) {
  let done = 0, skipped = 0, copied = 0;
  const errors: string[] = [];
  for (const outcome of outcomes) {
    if (outcome.status === "failed") {
      errors.push([formatPath(outcome.path), outcome.step, outcome.error,
        ...outcome.recoveryPaths.map(formatPath)].join(" · "));
    } else if (outcome.status === "skipped") {
      skipped++;
    } else if (mode === "cut" && outcome.step === "copy") {
      copied++;
    } else if (outcome.step !== "trash") {
      done++;
    }
  }
  if (updatedCut && retryPaths && errors.length > retryPaths.length) {
    errors.push("Review failed files before selecting them again.");
  }
  const message = [
    cancelled && "Transfer cancelled",
    transferSummary(mode, done, skipped),
    copied && transferSummary("copy", copied, 0),
    ...errors,
  ].filter(Boolean).join(" · ");
  return { message, error: errors.length > 0 };
}
