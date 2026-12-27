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

it("rejects pending reads and writes on malformed output without replaying them", async () => {
  const backend = new BackendProcess(() => "test");
  const broken = child(1), replacement = child(2);
  const read = backend.invoke("open_folder");
  const write = backend.invoke("move_paths");
  broken.stdout.write('broken private data\n{"id":2,"ok":true,"result":true}\n');
  await expect(read).rejects.toThrow(/^Invalid backend response\./);
  await expect(write).rejects.toThrow(/^Invalid backend response\./);
  expect(broken.kill).toHaveBeenCalledOnce();
  expect(backend.pid).toBeUndefined();

  const next = backend.invoke("app_info");
  broken.stdout.write('{"id":3,"ok":true,"result":"stale"}\n');
  broken.emit("exit", 1);
  expect(replacement.stdin.read().toString().trim().split("\n").map((line: string) => JSON.parse(line)))
    .toEqual([{ id: 3, cmd: "app_info", args: {} }]);
  replacement.stdout.write('{"id":3,"ok":true,"result":"current"}\n');
  await expect(next).resolves.toBe("current");
  backend.stop();
}, 1500);

it.each(["null", "{}", '{"id":1}', '{"event":"error"}'])(
  "fails the session on an invalid protocol envelope %s",
  async line => {
    const backend = new BackendProcess(() => "test");
    const proc = child(1);
    const response = backend.invoke("open_folder");
    proc.stdout.write(line + "\n");
    await expect(response).rejects.toThrow("Invalid backend response");
  },
  1500,
);

it("accepts fragmented replies and multiple frames interleaved with watch events", async () => {
  const backend = new BackendProcess(() => "test");
  const proc = child(1);
  const changed = vi.fn();
  backend.on("folder-changed", changed);
  const first = backend.invoke("open_folder");
  const second = backend.invoke("app_info");
  proc.stdout.write('{"id":2,"ok":tr');
  proc.stdout.write('ue,"result":null}\n{"event":"folder-changed","payload":"album"}\n' +
    '{"id":1,"ok":false,"error":"Folder unavailable"}\n');
  await expect(second).resolves.toBeNull();
  await expect(first).rejects.toThrow("Folder unavailable");
  expect(changed).toHaveBeenCalledWith("album");
  expect(backend.pid).toBe(1);
  backend.stop();
});
