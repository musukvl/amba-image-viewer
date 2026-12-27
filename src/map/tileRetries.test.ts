import { afterEach, expect, it, vi } from "vitest";
import { TileRetries } from "./tileRetries";

afterEach(() => { vi.useRealTimers(); });

it("bounds persistent errors and coalesces duplicate failures per tile", () => {
  vi.useFakeTimers();
  const calls: string[] = [];
  const retries = new TileRetries(url => { calls.push(url); retries.failed(url); });
  retries.failed("offline");
  retries.failed("offline");
  retries.failed("rate-limited");
  vi.advanceTimersByTime(1400);
  expect(calls).toEqual([]);
  vi.advanceTimersByTime(60000);
  expect(calls.sort()).toEqual(["offline", "offline", "rate-limited", "rate-limited"]);
  expect(vi.getTimerCount()).toBe(0);
});

it("leaves successful tiles alone and drops timers on pan, manual retry and unmount", () => {
  vi.useFakeTimers();
  const retry = vi.fn();
  const requests = new TileRetries(retry);
  for (const url of ["success", "gone", "failed"]) requests.failed(url);
  requests.clear("success");
  requests.retain(new Set(["success", "failed"]));
  requests.retryNow();
  expect(retry).toHaveBeenCalledExactlyOnceWith("failed");
  requests.failed("failed");
  requests.retain(new Set());
  expect(vi.getTimerCount()).toBe(0);
});
