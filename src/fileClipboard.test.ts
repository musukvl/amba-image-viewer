import { expect, it, vi } from "vitest";
import { createFileClipboard } from "./fileClipboard";

const cut = () => ({ mode: "cut" as const, sources: ["a", "b"] });

function setup() {
  const system = { read: vi.fn(async () => ["external"]), write: vi.fn(async (_paths: string[]) => {}) };
  return { system, clipboard: createFileClipboard(system) };
}

it("keeps a cancelled cut and retries only failed sources until the cut finishes", async () => {
  const { clipboard, system } = setup();
  const first = cut();
  clipboard.stage(first, vi.fn());
  expect(clipboard.completeCut(first, null)).toBe(false);
  expect(await clipboard.read()).toBe(first);
  expect(clipboard.completeCut(first, ["b"])).toBe(true);
  const retry = await clipboard.read();
  expect(retry).toEqual({ mode: "cut", sources: ["b"] });
  expect(system.read).not.toHaveBeenCalled();
  expect(clipboard.completeCut(retry, [])).toBe(true);
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: ["external"] });
  expect(system.write).not.toHaveBeenCalled();
});

it("ignores an earlier paste or a drag even when the file list is identical", async () => {
  const { clipboard } = setup();
  const first = cut();
  clipboard.stage(first, vi.fn());
  const newer = { ...first };
  clipboard.stage(newer, vi.fn());
  expect(clipboard.completeCut(first, ["b"])).toBe(false);
  expect(clipboard.completeCut({ ...newer }, [])).toBe(false);
  expect(await clipboard.read()).toBe(newer);
});

it("preserves a newer cut while a system clipboard write finishes", async () => {
  const { clipboard, system } = setup();
  let finish!: () => void;
  system.write.mockImplementationOnce(() => new Promise<void>(resolve => { finish = resolve; }));
  clipboard.stage({ mode: "copy", sources: ["old"] }, vi.fn());
  await Promise.resolve();
  expect(system.write).toHaveBeenCalledWith(["old"]);
  const latest = { mode: "cut" as const, sources: ["new"] };
  clipboard.stage(latest, vi.fn());
  finish();
  expect(await clipboard.read()).toBe(latest);
});

it("falls back to local copy when the system clipboard is unavailable", async () => {
  const { clipboard, system } = setup();
  system.write.mockRejectedValueOnce(new Error("busy"));
  const fallback = vi.fn();
  clipboard.stage({ mode: "copy", sources: ["a"] }, fallback);
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: ["a"] });
  expect(fallback).toHaveBeenCalledOnce();
  expect(system.read).not.toHaveBeenCalled();
});
