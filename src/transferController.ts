import type { ConflictChoice, FileOutcome, FileOpResult, TransferReview } from "./types";

export type Decision = { choice: ConflictChoice; remaining: boolean };
// An explicit (possibly empty) map limits clipboard transfers to the selected
// rows and their children. Drag and drop uses the default photo grouping.
export type TransferChildren = Record<string, string[]>;
export type TransferSelection = { sources: string[]; mode: "copy" | "cut"; children?: TransferChildren };
type TransferRequest = TransferSelection & { destDir: string };
export type TransferResult = {
  outcomes: FileOutcome[];
  cancelled: boolean;
  // null leaves the clipboard alone. An empty list finishes an active cut.
  retryPaths: string[] | null;
};
type Dependencies = {
  isCurrent?: () => boolean;
  plan: (sources: string[], destDir: string) => Promise<TransferReview[]>;
  decide: (unit: TransferReview) => Promise<Decision | null>;
  reviewAgain?: () => boolean;
  execute: (mode: TransferRequest["mode"], sources: string[], destDir: string,
    plan: TransferReview[], choices: ConflictChoice[]) => Promise<FileOpResult | { reviewChanged: true }>;
};

// Each review starts with fresh decisions, even if a previous review
// applied one choice to all remaining conflicts.
async function collectChoices(plan: TransferReview[], decide: Dependencies["decide"]) {
  const choices: ConflictChoice[] = [];
  let remaining: ConflictChoice | undefined;
  for (const unit of plan) {
    if (!unit.conflict) {
      choices.push("keepBoth");
    } else if (remaining && !(remaining === "replace" && unit.replaceBlocked)) {
      choices.push(remaining);
    } else {
      const decision = await decide(unit);
      if (!decision) return null;
      choices.push(decision.choice);
      if (decision.remaining) remaining = decision.choice;
    }
  }
  return choices;
}

export async function transfer({ sources, destDir, mode }: TransferRequest, io: Dependencies): Promise<TransferResult> {
  const cancelled: TransferResult = { outcomes: [], cancelled: true, retryPaths: null };
  for (;;) {
    const plan = await io.plan(sources, destDir);
    if (io.isCurrent && !io.isCurrent()) return cancelled;
    const choices = await collectChoices(plan, io.decide);
    if (!choices || (io.isCurrent && !io.isCurrent())) return cancelled;

    const result = await io.execute(mode, sources, destDir, plan, choices);
    if (!("reviewChanged" in result)) {
      const { outcomes } = result;
      const retryPaths = mode === "cut" ? remainingCutPaths(outcomes, plan) : null;
      return { outcomes, cancelled: false, retryPaths };
    }
    // Only an explicit preflight rejection is safe to repeat. A transport
    // error could mean the backend has already applied some changes.
    if (!io.reviewAgain?.()) return cancelled;
  }
}

// Re-plan only original units. Companions may have been copy-only, including
// after another move failed. Never promote one to an independent cut.
export function remainingCutPaths(outcomes: FileOutcome[], plan: TransferReview[]) {
  const failed = new Set(outcomes.filter(o => o.status === "failed" && o.destination != null &&
    o.step !== "cleanup" && !o.recoveryPaths.length).map(o => o.path));
  return plan.filter(unit => failed.has(unit.members[0]?.path)).map(unit => unit.source);
}
