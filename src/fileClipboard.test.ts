import { expect, it, vi } from "vitest";
import { createFileClipboard } from "./fileClipboard";

const cut = () => ({ mode: "cut" as const, sources: ["a", "b"] });

function setup() {
  const system = { read: vi.fn(async () => ["external"]), write: vi.fn(async (_paths: string[]) => {}) };
  return { system, clipboard: createFileClipboard(system) };
}

function linuxClipboard() {
  const { system } = setup();
  const cut = { write: vi.fn(async (_paths: string[]) => {}), check: vi.fn(async (_clear: boolean) => true) };
  return { ...cut, clipboard: createFileClipboard({ ...system, cut }) };
}

it("drops a published cut when Files consumes or replaces it", async () => {
  const { clipboard, write, check } = linuxClipboard();
  const first = cut();
  clipboard.stage(first, vi.fn());
  expect(await clipboard.read()).toBe(first);
  expect(write).toHaveBeenCalledWith(first.sources);
  check.mockResolvedValueOnce(false);
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: ["external"] });
  expect(clipboard.completeCut(first, [])).toBe(false);
  expect(check).not.toHaveBeenCalledWith(true);
});

it("keeps a cancelled system cut but removes the original list before retrying locally", async () => {
  const { clipboard, check, write } = linuxClipboard();
  const first = cut();
  clipboard.stage(first, vi.fn());
  await clipboard.read();
  expect(clipboard.completeCut(first, null)).toBe(false);
  expect(await clipboard.read()).toBe(first);
  expect(check).not.toHaveBeenCalledWith(true);
  expect(clipboard.completeCut(first, ["b"])).toBe(true);
  expect(await clipboard.read()).toEqual({ mode: "cut", sources: ["b"] });
  expect(check).toHaveBeenLastCalledWith(true);
  expect(write).toHaveBeenCalledOnce();
});

it("keeps a local cut if a selection cannot safely be moved by Files", async () => {
  const { clipboard, write, check } = linuxClipboard();
  write.mockRejectedValueOnce(new Error("shared sidecar"));
  const fallback = vi.fn();
  const first = cut();
  clipboard.stage(first, fallback);
  expect(await clipboard.read()).toBe(first);
  expect(fallback).toHaveBeenCalledOnce();
  expect(check).not.toHaveBeenCalled();
});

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
