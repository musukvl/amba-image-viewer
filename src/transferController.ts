import { errorMessage } from "./backend";
import type { ConflictChoice, FileOpResult, FileOutcome } from "./types";

export type Decision = { choice: ConflictChoice; remaining: boolean };
export type TransferRequest = { sources: string[]; destDir: string; mode: "copy" | "cut" };
type Dependencies = {
  conflicts: (sources: string[], destDir: string) => Promise<string[]>;
  decide: (source: string) => Promise<Decision | null>;
  execute: (sources: string[], destDir: string, choice: ConflictChoice) => Promise<FileOpResult>;
};

export async function transfer(request: TransferRequest, io: Dependencies) {
  const outcomes: FileOutcome[] = [];
  let remaining: ConflictChoice | undefined;
  const { sources, destDir } = request;
  for (const source of sources) {
    let step = "preview";
    try {
      let choice: ConflictChoice = "keepBoth";
      if ((await io.conflicts([source], destDir)).length) {
        const decision = remaining ? { choice: remaining, remaining: true } : await io.decide(source);
        if (!decision) return { outcomes, cancelled: true };
        choice = decision.choice;
        if (decision.remaining) remaining = choice;
      }
      step = request.mode === "cut" ? "move" : "copy";
      const result = await io.execute([source], destDir, choice);
      outcomes.push(...result.outcomes);
    } catch (error) {
      // A disconnected share or bridge error may reject the command before
      // any per-file results arrive. Keep all earlier results in the summary.
      outcomes.push({
        path: source, destination: null, status: "failed", step,
        code: "commandFailed", error: errorMessage(error),
        recoveryPaths: [], affectedFolders: [],
      });
      break;
    }
  }
  return { outcomes, cancelled: false };
}
