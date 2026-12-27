import { ChildProcessWithoutNullStreams, spawn } from "node:child_process";
import { EventEmitter } from "node:events";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { fileURLToPath } from "node:url";

type Pending = {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
};

function backendBinaryName(): string {
  return process.platform === "win32" ? "amba-backend.exe" : "amba-backend";
}

export function resolveBackendBinary(): string {
  const here = path.dirname(fileURLToPath(import.meta.url));
  const profile = process.env.VITE_DEV_SERVER_URL ? "debug" : "release";
  const binary = process.defaultApp
    ? path.resolve(here, "..", "backend", "target", profile, backendBinaryName())
    : path.join(process.resourcesPath, backendBinaryName());
  if (!fs.existsSync(binary)) {
    throw new Error("Amba backend binary was not found at " + binary);
  }
  return binary;
}

export class BackendProcess extends EventEmitter {
  private child: ChildProcessWithoutNullStreams | null = null;
  private clearCloudCache?: () => void;
  private nextId = 1;
  private pending = new Map<number, Pending>();
  private buffer = "";

  get pid(): number | undefined {
    return this.child?.pid;
  }

  start(): void {
    if (this.child) {
      return;
    }
    const binary = resolveBackendBinary();
    console.info("Starting Amba backend", binary);
    // The Rust process may be terminated without running destructors.
    // Keep temporary cloud originals private and remove them on exit.
    const cache = process.platform === "linux"
      ? fs.mkdtempSync(path.join(os.tmpdir(), "amba-cloud-")) : undefined;
    const clearCache = () => {
      if (!cache || this.clearCloudCache !== clearCache) return;
      try {
        fs.rmSync(cache, { force: true, recursive: true });
        this.clearCloudCache = undefined;
      } catch (error) {
        console.warn("Could not remove temporary OneDrive files", error);
      }
    };
    this.clearCloudCache = clearCache;
    this.child = spawn(binary, [], {
      env: cache ? { ...process.env, AMBA_ONEDRIVE_CACHE: cache } : process.env,
      stdio: ["pipe", "pipe", "pipe"],
    });
    this.child.stdout.setEncoding("utf8");
    this.child.stdout.on("data", (chunk: string) => this.onData(chunk));
    this.child.stderr.setEncoding("utf8");
    this.child.stderr.on("data", (chunk: string) => {
      process.stderr.write(chunk);
    });
    this.child.on("exit", (code) => {
      clearCache();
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
    this.clearCloudCache?.();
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
