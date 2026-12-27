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
  { outcomes, cancelled }: TransferResult,
) {
  let done = 0, skipped = 0, copied = 0;
  let failed = 0;
  for (const outcome of outcomes) {
    if (outcome.status === "failed") {
      failed++;
    } else if (outcome.status === "skipped") {
      skipped++;
    } else if (mode === "cut" && outcome.step === "copy") {
      copied++;
    } else if (outcome.step !== "trash") {
      done++;
    }
  }
  const message = [
    cancelled && "Transfer cancelled",
    transferSummary(mode, done, skipped),
    copied && transferSummary("copy", copied, 0),
    failed && `Failed ${failed} · View results`,
  ].filter(Boolean).join(" · ");
  return { message, error: failed > 0 };
}
