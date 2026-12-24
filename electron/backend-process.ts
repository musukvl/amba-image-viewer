import { ChildProcessWithoutNullStreams, spawn } from "node:child_process";
import { EventEmitter } from "node:events";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

type Pending = {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
};

function backendBinaryName(): string {
  return process.platform === "win32" ? "amba-backend.exe" : "amba-backend";
}

export function resolveBackendBinary(): string {
  const packaged = path.join(process.resourcesPath, backendBinaryName());
  if (fs.existsSync(packaged)) {
    return packaged;
  }

  const here = path.dirname(fileURLToPath(import.meta.url));
  const roots = [
    path.resolve(here, ".."),
    path.resolve(here, "../.."),
    process.cwd(),
  ];
  const names = [
    path.join("backend", "target", "release", backendBinaryName()),
    path.join("backend", "target", "debug", backendBinaryName()),
  ];
  for (const root of roots) {
    for (const relative of names) {
      const candidate = path.join(root, relative);
      if (fs.existsSync(candidate)) {
        return candidate;
      }
    }
  }
  throw new Error("Amba backend binary was not found. Build it with cargo.");
}

export class BackendProcess extends EventEmitter {
  private child: ChildProcessWithoutNullStreams | null = null;
  private nextId = 1;
  private pending = new Map<number, Pending>();
  private buffer = "";

  start(): void {
    if (this.child) {
      return;
    }
    const binary = resolveBackendBinary();
    this.child = spawn(binary, [], {
      stdio: ["pipe", "pipe", "pipe"],
    });
    this.child.stdout.setEncoding("utf8");
    this.child.stdout.on("data", (chunk: string) => this.onData(chunk));
    this.child.stderr.setEncoding("utf8");
    this.child.stderr.on("data", (chunk: string) => {
      process.stderr.write(chunk);
    });
    this.child.on("exit", (code) => {
      const error = new Error(`Amba backend exited${code == null ? "" : ` (${code})`}`);
      for (const pending of this.pending.values()) {
        pending.reject(error);
      }
      this.pending.clear();
      this.child = null;
    });
  }

  invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
    this.start();
    const child = this.child;
    if (!child) {
      return Promise.reject(new Error("Amba backend is not running"));
    }
    const id = this.nextId;
    this.nextId += 1;
    const payload = `${JSON.stringify({ id, cmd, args })}\n`;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      child.stdin.write(payload, (err) => {
        if (err) {
          this.pending.delete(id);
          reject(err);
        }
      });
    });
  }

  stop(): void {
    this.child?.kill();
    this.child = null;
  }

  private onData(chunk: string): void {
    this.buffer += chunk;
    let newline = this.buffer.indexOf("\n");
    while (newline >= 0) {
      const line = this.buffer.slice(0, newline).trim();
      this.buffer = this.buffer.slice(newline + 1);
      if (line) {
        this.handleLine(line);
      }
      newline = this.buffer.indexOf("\n");
    }
  }

  private handleLine(line: string): void {
    let message: {
      id?: number;
      ok?: boolean;
      result?: unknown;
      error?: string;
      event?: string;
      payload?: unknown;
    };
    try {
      message = JSON.parse(line) as typeof message;
    } catch {
      return;
    }
    if (message.event) {
      this.emit(message.event, message.payload);
      return;
    }
    if (typeof message.id !== "number") {
      return;
    }
    const pending = this.pending.get(message.id);
    if (!pending) {
      return;
    }
    this.pending.delete(message.id);
    if (message.ok) {
      pending.resolve(message.result);
      return;
    }
    pending.reject(new Error(message.error || "Backend command failed"));
  }
}
