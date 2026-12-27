import type { ConflictChoice, FileOutcome, FileOpResult, TransferReview } from "./types";

export type Decision = { choice: ConflictChoice; remaining: boolean };
export type TransferRequest = { sources: string[]; destDir: string; mode: "copy" | "cut" };
type Dependencies = {
  isCurrent?: () => boolean;
  plan: (sources: string[], destDir: string) => Promise<TransferReview[]>;
  decide: (unit: TransferReview) => Promise<Decision | null>;
  reviewAgain?: () => boolean;
  execute: (mode: TransferRequest["mode"], sources: string[], destDir: string,
    plan: TransferReview[], choices: ConflictChoice[]) => Promise<FileOpResult | { reviewChanged: true }>;
};

// Collect decisions before the first write. The backend checks the entire
// review again, including companions and originally absent destinations.
export async function transfer({ sources, destDir, mode }: TransferRequest, io: Dependencies) {
  for (;;) {
    const plan = await io.plan(sources, destDir);
    if (io.isCurrent && !io.isCurrent()) return { outcomes: [], cancelled: true };
    const choices: ConflictChoice[] = [];
    let remaining: ConflictChoice | undefined;
    for (const unit of plan) {
      if (!unit.conflict) {
        choices.push("keepBoth");
      } else if (remaining && !(remaining === "replace" && unit.replaceBlocked)) {
        choices.push(remaining);
      } else {
        const decision = await io.decide(unit);
        if (!decision) return { outcomes: [], cancelled: true };
        choices.push(decision.choice);
        if (decision.remaining) remaining = decision.choice;
      }
    }
    if (io.isCurrent && !io.isCurrent()) return { outcomes: [], cancelled: true };
    const result = await io.execute(mode, sources, destDir, plan, choices);
    if (!("reviewChanged" in result)) {
      return { outcomes: result.outcomes, cancelled: false, plan };
    }
    // Only an explicit preflight rejection is safe to repeat. A transport
    // error could mean the backend has already applied some changes.
    if (!io.reviewAgain?.()) return { outcomes: [], cancelled: true };
  }
}

// Re-plan only original units. Companions may have been copy-only, including
// after another move failed. Never promote one to an independent cut.
export function remainingCutPaths(outcomes: FileOutcome[], plan: TransferReview[]) {
  const failed = new Set(outcomes.filter(o => o.status === "failed" && o.destination != null &&
    o.step !== "cleanup" && !o.recoveryPaths.length).map(o => o.path));
  return plan.filter(unit => failed.has(unit.members[0]?.path)).map(unit => unit.source);
}
