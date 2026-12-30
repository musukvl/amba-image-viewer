import { expect, it, vi } from "vitest";
import { createFileClipboard } from "./fileClipboard";

const cut = () => ({ mode: "cut" as const, sources: ["a", "b"] });

function setup() {
  const system = {
    read: vi.fn(async () => ({ sources: ["external"], cutSequence: null as number | null })),
    write: vi.fn(async (_paths: string[]) => {}),
  };
  return { system, clipboard: createFileClipboard(system) };
}

it("drops a published cut when Files consumes or replaces it", async () => {
  const { clipboard, nativeCut: { write, check } } = setupNative();
  const first = cut();
  clipboard.stage(first, vi.fn());
  expect(await clipboard.read()).toBe(first);
  expect(write).toHaveBeenCalledWith(first.sources);
  check.mockResolvedValueOnce(false);
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: ["external"] });
  expect(await clipboard.completeCut(first, [])).toBe(false);
  expect(check).not.toHaveBeenCalledWith(42, true);
});

it("keeps a cancelled system cut but removes the original list before retrying locally", async () => {
  const { clipboard, nativeCut: { write, check } } = setupNative();
  const first = cut();
  clipboard.stage(first, vi.fn());
  await clipboard.read();
  expect(await clipboard.completeCut(first, null)).toBe(false);
  expect(await clipboard.read()).toBe(first);
  expect(check).not.toHaveBeenCalledWith(42, true);
  expect(await clipboard.completeCut(first, ["b"])).toBe(true);
  expect(await clipboard.read()).toEqual({ mode: "cut", sources: ["b"] });
  expect(check).toHaveBeenLastCalledWith(42, true);
  expect(write).toHaveBeenCalledOnce();
});

it("keeps a local cut if a selection cannot safely be moved by Files", async () => {
  const { clipboard, nativeCut: { write, check } } = setupNative();
  write.mockRejectedValueOnce(new Error("shared sidecar"));
  const fallback = vi.fn();
  const first = cut();
  clipboard.stage(first, fallback);
  expect(await clipboard.read()).toBe(first);
  expect(fallback).toHaveBeenCalledExactlyOnceWith("local");
  expect(check).not.toHaveBeenCalled();
});

it("keeps a cancelled cut and retries only failed sources until the cut finishes", async () => {
  const { clipboard, system } = setup();
  const first = cut();
  clipboard.stage(first, vi.fn());
  expect(await clipboard.completeCut(first, null)).toBe(false);
  expect(await clipboard.read()).toBe(first);
  expect(await clipboard.completeCut(first, ["b"])).toBe(true);
  const retry = await clipboard.read();
  expect(retry).toEqual({ mode: "cut", sources: ["b"] });
  expect(system.read).not.toHaveBeenCalled();
  expect(await clipboard.completeCut(retry, [])).toBe(true);
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: ["external"] });
  expect(system.write).not.toHaveBeenCalled();
});

it("ignores an earlier paste or a drag even when the file list is identical", async () => {
  const { clipboard } = setup();
  const first = cut();
  clipboard.stage(first, vi.fn());
  const newer = { ...first };
  clipboard.stage(newer, vi.fn());
  expect(await clipboard.completeCut(first, ["b"])).toBe(false);
  expect(await clipboard.completeCut({ ...newer }, [])).toBe(false);
  expect(await clipboard.read()).toBe(newer);
});

it("reports system copy only after the external file list is ready", async () => {
  const { clipboard, system } = setup();
  const ready = vi.fn();
  clipboard.stage({ mode: "copy", sources: ["a", "b"] }, ready);
  await Promise.resolve();
  expect(system.write).toHaveBeenCalledWith(["a", "b"]);
  expect(ready).not.toHaveBeenCalled();
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: ["external"] });
  expect(ready).toHaveBeenCalledExactlyOnceWith("system");
});

it("preserves a newer cut while a system clipboard write finishes", async () => {
  const { clipboard, system } = setup();
  let finish!: () => void;
  system.write.mockImplementationOnce(() => new Promise<void>(resolve => { finish = resolve; }));
  const ready = vi.fn();
  clipboard.stage({ mode: "copy", sources: ["old"] }, ready);
  await Promise.resolve();
  expect(system.write).toHaveBeenCalledWith(["old"]);
  const latest = { mode: "cut" as const, sources: ["new"] };
  clipboard.stage(latest, vi.fn());
  finish();
  expect(await clipboard.read()).toBe(latest);
  expect(ready).not.toHaveBeenCalled();
});

it("falls back to local copy when the system clipboard is unavailable", async () => {
  const { clipboard, system } = setup();
  system.write.mockRejectedValueOnce(new Error("busy"));
  const fallback = vi.fn();
  clipboard.stage({ mode: "copy", sources: ["a"] }, fallback);
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: ["a"] });
  expect(fallback).toHaveBeenCalledExactlyOnceWith("local");
  expect(system.read).not.toHaveBeenCalled();
});

it("reports a mixed OneDrive selection as local without publishing a partial list", async () => {
  const { clipboard, system } = setup();
  const ready = vi.fn();
  const selection = { mode: "copy" as const, sources: ["a", "onedrive://account/b"] };
  clipboard.stage(selection, ready);
  expect(await clipboard.read()).toBe(selection);
  expect(ready).toHaveBeenCalledExactlyOnceWith("local");
  expect(system.write).not.toHaveBeenCalled();
});

function setupNative() {
  const { system } = setup();
  const nativeCut = {
    write: vi.fn(async (_paths: string[]) => 42),
    check: vi.fn(async (_sequence: number, _clear: boolean) => true),
  };
  return { system, nativeCut, clipboard: createFileClipboard({ ...system, cut: nativeCut }) };
}

it("uses Explorer's move flag and keeps retries limited to the exact selected files", async () => {
  const { clipboard, system, nativeCut } = setupNative();
  system.read.mockResolvedValueOnce({ sources: ["a.jpg", "b.jpg"], cutSequence: 81 });
  const selection = await clipboard.read();
  expect(selection).toEqual({ mode: "cut", sources: ["a.jpg", "b.jpg"], exactFiles: true });
  expect(await clipboard.completeCut(selection, null)).toBe(false);
  expect(await clipboard.read()).toBe(selection);
  expect(await clipboard.isCurrentCut(selection)).toBe(true);
  expect(await clipboard.completeCut(selection, ["b.jpg"])).toBe(true);
  expect(nativeCut.check).toHaveBeenLastCalledWith(81, true);
  const retry = await clipboard.read();
  expect(retry).toEqual({ mode: "cut", sources: ["b.jpg"], exactFiles: true });
  expect(await clipboard.isCurrentCut(retry)).toBe(true);
  expect(await clipboard.completeCut(retry, [])).toBe(true);
  expect((await clipboard.read()).mode).toBe("copy");
  expect(nativeCut.write).not.toHaveBeenCalled();
});

it("abandons an Explorer cut replaced during a conflict review", async () => {
  const { clipboard, system, nativeCut } = setupNative();
  system.read.mockResolvedValueOnce({ sources: ["a.jpg"], cutSequence: 84 });
  const selection = await clipboard.read();
  nativeCut.check.mockResolvedValue(false);
  expect(await clipboard.isCurrentCut(selection)).toBe(false);
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: ["external"] });
  expect(nativeCut.check).not.toHaveBeenCalledWith(84, true);
});

it("publishes a Windows move, preserves cancellation and consumes only its own cut", async () => {
  const { clipboard, nativeCut, system } = setupNative();
  const selection = cut();
  const ready = vi.fn();
  clipboard.stage(selection, ready);
  expect(await clipboard.read()).toBe(selection);
  expect(nativeCut.write).toHaveBeenCalledExactlyOnceWith(selection.sources);
  expect(nativeCut.check).toHaveBeenCalledWith(42, false);
  expect(ready).toHaveBeenCalledExactlyOnceWith("system");
  expect(system.write).not.toHaveBeenCalled();
  expect(await clipboard.completeCut(selection, null)).toBe(false);
  expect(nativeCut.check).not.toHaveBeenCalledWith(42, true);
  expect(await clipboard.completeCut(selection, ["b"])).toBe(true);
  expect(nativeCut.check).toHaveBeenLastCalledWith(42, true);
  const retry = await clipboard.read();
  expect(retry).toEqual({ mode: "cut", sources: ["b"] });
  expect(await clipboard.completeCut(retry, [])).toBe(true);
  expect(nativeCut.write).toHaveBeenCalledOnce();
  expect((await clipboard.read()).mode).toBe("copy");
});

it("drops a cut when Explorer consumes it or replaces it with a copy of the same files", async () => {
  const { clipboard, nativeCut, system } = setupNative();
  const selection = cut();
  clipboard.stage(selection, vi.fn());
  system.read.mockResolvedValue({ sources: selection.sources, cutSequence: null });
  nativeCut.check.mockResolvedValue(false);
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: selection.sources });
  expect(await clipboard.completeCut(selection, [])).toBe(false);
  expect(nativeCut.check).not.toHaveBeenCalledWith(42, true);
});

it("does not replace a newer external copy with retries after a partial move", async () => {
  const { clipboard, nativeCut } = setupNative();
  const selection = cut();
  clipboard.stage(selection, vi.fn());
  expect(await clipboard.read()).toBe(selection);
  nativeCut.check.mockResolvedValue(false);
  expect(await clipboard.completeCut(selection, ["b"])).toBe(false);
  expect(await clipboard.read()).toEqual({ mode: "copy", sources: ["external"] });
});

it("keeps a failed native cut inside Amba and retires the previous Windows move", async () => {
  const { clipboard, nativeCut } = setupNative();
  clipboard.stage(cut(), vi.fn());
  await clipboard.read();
  const newer = cut();
  const ready = vi.fn();
  nativeCut.write.mockRejectedValueOnce(new Error("shared XMP"));
  clipboard.stage(newer, ready);
  expect(await clipboard.read()).toBe(newer);
  expect(ready).toHaveBeenCalledExactlyOnceWith("local");
  expect(nativeCut.check).toHaveBeenLastCalledWith(42, true);
});
