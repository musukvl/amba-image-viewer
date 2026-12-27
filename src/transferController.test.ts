import { expect, it, vi } from "vitest";
import { transferNotice } from "./transfer";
import { remainingCutPaths, transfer } from "./transferController";
import type { FileOutcome } from "./types";

const request = { sources: ["a","b","c"], destDir: "/dest", mode: "cut" as const };
const units = request.sources.map(source => ({
  source, conflict: source !== "b", members: [{ path: source, revision: "1" }], destinations: [], obsolete: [],
}));
const plan = async () => units;
const empty = { message: "", partialFailure: null, outcomes: [] };

it("asks again when Apply to remaining would replace a protected destination", async () => {
  const review = [units[0], { ...units[2], replaceBlocked: "Cannot verify replacement" }];
  const decide = vi.fn()
    .mockResolvedValueOnce({ choice: "replace", remaining: true })
    .mockResolvedValueOnce({ choice: "keepBoth", remaining: false });
  const execute = vi.fn(async () => empty);
  await transfer(request, { plan: async () => review, decide, execute });
  expect(decide).toHaveBeenCalledTimes(2);
  expect(execute).toHaveBeenCalledWith("cut", request.sources, "/dest", review, ["replace", "keepBoth"]);
});

it.each(["replace", "skip", "keepBoth"] as const)("applies %s to remaining conflicts only", async choice => {
  const decide = vi.fn(async () => ({ choice, remaining: true }));
  const execute = vi.fn(async () => empty);
  await transfer(request, { plan, decide, execute });
  expect(decide).toHaveBeenCalledTimes(1);
  expect(execute).toHaveBeenCalledExactlyOnceWith("cut", request.sources, "/dest", units, [choice, "keepBoth", choice]);
});

it("discards Apply to remaining when a changed batch is reviewed again", async () => {
  const decide = vi.fn()
    .mockResolvedValueOnce({ choice: "replace", remaining: true })
    .mockResolvedValueOnce({ choice: "skip", remaining: true });
  const execute = vi.fn().mockResolvedValueOnce({ reviewChanged: true }).mockResolvedValueOnce(empty);
  const review = vi.fn(plan);
  await transfer(request, { plan: review, decide, execute, reviewAgain: () => true });
  expect(review).toHaveBeenCalledTimes(2);
  expect(decide).toHaveBeenCalledTimes(2);
  expect(execute.mock.calls[1][4]).toEqual(["skip", "keepBoth", "skip"]);
});

it("cancels the entire review before executing any changes", async () => {
  const decide = vi.fn().mockResolvedValueOnce({choice:"skip", remaining:false}).mockResolvedValueOnce(null);
  const execute = vi.fn(async () => empty);
  const result = await transfer(request, { plan, decide, execute });
  expect(result.cancelled).toBe(true);
  expect(execute).not.toHaveBeenCalled();
});

it("preserves completed outcomes alongside disconnected files", async () => {
  const outcomes = ["completed","failed"].map((status,i) => ({
    path: request.sources[i], destination: null, status, step: "move",
    code: i ? "transferFailed" : null, error: i ? "Share disconnected" : null,
    recoveryPaths: [], affectedFolders: [],
  } as FileOutcome));
  const result = await transfer(request, { plan, decide: async () => ({choice:"replace",remaining:true}),
    execute: async () => ({ ...empty, outcomes }) });
  expect(result.outcomes).toEqual(outcomes);
});

it("never resubmits a stale Replace decision", async () => {
  const execute = vi.fn().mockRejectedValue(new Error("Transfer changed"));
  await expect(transfer(request, { plan, decide: async () => ({ choice:"replace", remaining:true }),
    execute })).rejects.toThrow("Transfer changed");
  expect(execute).toHaveBeenCalledTimes(1);
});

it("plans and executes 1000 inputs in two calls", async () => {
  const sources = Array.from({length: 1000}, (_,i) => String(i));
  const review = vi.fn(async () => sources.map(source => ({...units[1], source})));
  const execute = vi.fn(async () => empty);
  await transfer({...request, sources}, { plan:review, decide:vi.fn(), execute });
  expect(review).toHaveBeenCalledTimes(1);
  expect(execute).toHaveBeenCalledTimes(1);
});

it.each(["plan", "decision"])("cancels a paste invalidated during %s", async stage => {
  let current = true;
  const execute = vi.fn(async () => empty);
  const decide = vi.fn(async () => {
    current = false;
    return { choice: "replace" as const, remaining: true };
  });
  const result = await transfer(request, {
    isCurrent: () => current,
    plan: async () => {
      if (stage === "plan") current = false;
      return units;
    },
    decide,
    execute,
  });
  expect(decide).toHaveBeenCalledTimes(stage === "plan" ? 0 : 1);
  expect(result.cancelled).toBe(true);
  expect(execute).not.toHaveBeenCalled();
});

it("limits the next cut review to unsuccessful sources", () => {
  const failed: FileOutcome = {
    path: "b", destination: "/dest/b", status: "failed", step: "move",
    code: "busy", error: "busy", recoveryPaths: [], affectedFolders: [],
  };
  expect(remainingCutPaths([
    { ...failed, path: "a", status: "completed" }, failed,
    { ...failed, path: "old.xmp", destination: null, step: "trash" },
    { ...failed, path: "c", step: "cleanup", recoveryPaths: ["c"] },
  ], units)).toEqual(["b"]);
});

it("never retries a companion as a cut after a partial move", () => {
  const member = (path: string) => ({ path, revision: "1" });
  const unit = { ...units[0], members: [member("a"), member("a.xmp")], copyOnly: [1] };
  const failed: FileOutcome = {
    path: "a.xmp", destination: "/dest/a.xmp", status: "failed", step: "validate",
    code: "changed", error: "changed", recoveryPaths: [], affectedFolders: [],
  };
  expect(remainingCutPaths([failed], [unit])).toEqual([]);
  expect(remainingCutPaths([failed], [{ ...unit, copyOnly: [] }])).toEqual([]);
  expect(remainingCutPaths([failed, { ...failed, path: "a" }], [unit])).toEqual(["a"]);
});

it("reports copied companions separately and omits cleanup from the transfer count", async () => {
  const moved: FileOutcome = {
    path: "a", destination: "/dest/a", status: "completed", step: "move",
    code: null, error: null, recoveryPaths: [], affectedFolders: [],
  };
  const outcomes: FileOutcome[] = [
    moved, { ...moved, path: "a.xmp", step: "copy" },
    { ...moved, path: "old.xmp", step: "trash", destination: null },
    { ...moved, path: "b", status: "skipped", step: "skip" },
    { ...moved, path: "c", status: "failed", error: "busy", recoveryPaths: ["backup"] },
  ];
  const result = await transfer(request, {
    plan, decide: async () => ({ choice: "replace", remaining: true }),
    execute: async () => ({ ...empty, outcomes }),
  });
  expect(result.retryPaths).toEqual([]);
  expect(transferNotice("cut", result, true)).toEqual({
    message: "Moved 1 item, skipped 1 · Copied 1 item · c · move · busy · backup · Review failed files before selecting them again.",
    error: true,
  });
});
