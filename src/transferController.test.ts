import { expect, it, vi } from "vitest";
import { transfer } from "./transferController";

const request = { sources: ["a","b","c"], destDir: "/dest", mode: "cut" as const };
const conflicts = async (sources: string[]) => sources[0] === "b" ? [] : sources;
const execute = async () => ({ outcomes: [], partialFailure: null, message: "" });
it.each(["replace", "skip", "keepBoth"] as const)("applies %s to remaining conflicts only", async choice => {
  const decide = vi.fn(async () => ({ choice, remaining: true }));
  const run = vi.fn(execute);
  await transfer(request, { conflicts, decide, execute: run });
  expect(decide).toHaveBeenCalledTimes(1);
  expect(run.mock.calls.map(args => args[2])).toEqual([choice, "keepBoth", choice]);
});
it("cancels before executing the current conflict and preserves earlier choices", async () => {
  const decide = vi.fn().mockResolvedValueOnce({choice:"skip", remaining:false}).mockResolvedValueOnce(null);
  const run = vi.fn(execute);
  const result = await transfer(request, { conflicts, decide, execute:run });
  expect(result.cancelled).toBe(true);
  expect(run).toHaveBeenCalledTimes(2);
  expect(run).toHaveBeenNthCalledWith(1, ["a"], "/dest", "skip");
});
