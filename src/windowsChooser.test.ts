import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { showWindowsChooser } from "../electron/windows-chooser";

const handle = Buffer.alloc(8);
handle.writeBigUInt64LE(123n);

function fixture() {
  const api = {
    allow: vi.fn(() => 1),
    foreground: vi.fn(() => 123),
    window: vi.fn((hwnd: bigint) => hwnd === 123n ? 456 : 123),
    visible: vi.fn(() => 1),
    activate: vi.fn(() => 1),
  };
  let close!: () => void;
  const pending = new Promise<void>(resolve => { close = resolve; });
  const invoke = vi.fn(() => pending);
  const open = () => showWindowsChooser(handle, 71, invoke, () => api);
  return { api, invoke, open, close };
}

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

it("grants the backend permission before opening and raises only the visible owned popup", async () => {
  const { api, invoke, open, close } = fixture();
  api.visible.mockReturnValueOnce(0);
  const result = open();
  expect(api.allow).toHaveBeenCalledWith(71);
  expect(api.allow).toHaveBeenCalledBefore(invoke);
  expect(invoke).toHaveBeenCalledWith("123");
  vi.advanceTimersByTime(50);
  expect(api.activate).not.toHaveBeenCalled();
  vi.advanceTimersByTime(500);
  expect(api.activate).toHaveBeenCalledExactlyOnceWith(456n);
  close();
  await result;
  expect(vi.getTimerCount()).toBe(0);
});

it("leaves a foreground chooser or another application alone", async () => {
  const { api, open, close } = fixture();
  const result = open();
  api.foreground.mockReturnValue(456);
  vi.advanceTimersByTime(100);
  expect(vi.getTimerCount()).toBe(0);
  expect(api.activate).not.toHaveBeenCalled();
  close();
  await result;
});

it("keeps the normal owner without requesting focus if Amba is already in the background", async () => {
  const { api, open, close, invoke } = fixture();
  api.foreground.mockReturnValue(999);
  const result = open();
  expect(invoke).toHaveBeenCalledWith("123");
  expect(api.allow).not.toHaveBeenCalled();
  expect(vi.getTimerCount()).toBe(0);
  close();
  await result;
});

it("never activates another window's popup and stops looking after two seconds", async () => {
  const { api, open, close } = fixture();
  api.window.mockReturnValue(789);
  const result = open();
  vi.advanceTimersByTime(2000);
  expect(vi.getTimerCount()).toBe(0);
  expect(api.activate).not.toHaveBeenCalled();
  close();
  await result;
});

it("stops work on success or failure and never reactivates the viewer after selecting an app", async () => {
  const { api, open, close } = fixture();
  const result = open();
  close();
  await result;
  await expect(showWindowsChooser(handle, 71, async () => { throw Error("missing"); }, () => api))
    .rejects.toThrow("missing");
  expect(vi.getTimerCount()).toBe(0);
  expect(api.activate).not.toHaveBeenCalled();
});
