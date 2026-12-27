import { EventEmitter } from "node:events";
import { PassThrough } from "node:stream";
import { expect, it, vi } from "vitest";
import { BackendProcess } from "../electron/backend-process";

const spawn = vi.hoisted(() => vi.fn());
vi.mock("node:child_process", () => ({ spawn }));

function child(pid: number) {
  const proc = Object.assign(new EventEmitter(), {
    pid, stdin: new PassThrough(), stdout: new PassThrough(), stderr: new PassThrough(),
    kill: vi.fn(),
  });
  spawn.mockReturnValueOnce(proc);
  return proc;
}

it("isolates old stdout, errors and exit after an immediate restart", async () => {
  const backend = new BackendProcess(() => "test");
  const old = child(1), current = child(2);
  const read = backend.invoke("open_folder");
  const write = backend.invoke("move_paths");
  old.stdout.write('{"id":');
  backend.stop();
  const next = backend.invoke("open_folder");
  old.emit("exit", 1);
  old.stdin.emit("error", new Error("closed"));
  old.stdout.write('3,"ok":true,"result":"stale"}\n');
  expect(backend.pid).toBe(2);
  expect(current.stdin.read().toString().trim().split("\n")).toHaveLength(1);
  current.stdout.write('{"id":3,"ok":true,"result":"current"}\n');
  await expect(read).rejects.toThrow("stopped");
  await expect(write).rejects.toThrow("stopped");
  await expect(next).resolves.toBe("current");
  backend.stop();
});

it.each(["error", "stdin", "exit"])("settles backend failure on %s and accepts a fresh request", async kind => {
  const backend = new BackendProcess(() => "test");
  const first = child(1), second = child(2);
  const failed = backend.invoke("move_paths");
  first.stdout.write("{");
  if (kind === "exit") first.emit("exit", 1);
  else (kind === "stdin" ? first.stdin : first).emit("error", new Error("failed"));
  await expect(failed).rejects.toThrow();
  expect(backend.pid).toBeUndefined();
  const next = backend.invoke("open_folder");
  second.stdout.write('{"id":2,"ok":true,"result":42}\n');
  await expect(next).resolves.toBe(42);
  backend.stop();
});
