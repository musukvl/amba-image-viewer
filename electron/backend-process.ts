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

type Session = {
  child: ChildProcessWithoutNullStreams;
  pending: Map<number, Pending>;
  buffer: string;
  clearCache: () => void;
};

export class BackendProcess extends EventEmitter {
  private current?: Session;
  private nextId = 1;

  constructor(private readonly binary = resolveBackendBinary) {
    super();
  }

  get pid(): number | undefined {
    return this.current?.child.pid;
  }

  start(): void {
    if (this.current) return;
    const binary = this.binary();
    const cache = process.platform === "linux"
      ? fs.mkdtempSync(path.join(os.tmpdir(), "amba-cloud-")) : undefined;
    const clearCache = () => {
      if (!cache) return;
      try {
        fs.rmSync(cache, { force: true, recursive: true });
      } catch (error) {
        console.warn("Could not remove temporary OneDrive files", error);
      }
    };
    let child: ChildProcessWithoutNullStreams;
    try {
      child = spawn(binary, [], {
        env: cache ? { ...process.env, AMBA_ONEDRIVE_CACHE: cache } : process.env,
        stdio: ["pipe", "pipe", "pipe"],
      });
    } catch (error) {
      clearCache();
      throw error;
    }
    const session: Session = { child, clearCache, pending: new Map(), buffer: "" };
    this.current = session;
    const fail = (error: Error) => this.finish(session, error, true);
    child.on("error", fail);
    child.stdin.on("error", fail);
    child.stdout.on("error", fail);
    child.stderr.on("error", fail);
    child.stdout.setEncoding("utf8");
    child.stdout.on("data", (chunk: string) => this.onData(session, chunk));
    child.stderr.on("data", chunk => process.stderr.write(chunk));
    child.once("exit", code => {
      this.finish(session, new Error(`Amba backend exited${code == null ? "" : ` (${code})`}`));
    });
  }

  // Detach before killing. A late exit or stream error can only settle
  // requests belonging to this child. Never replay a possibly applied write.
  private finish(session: Session, error: Error, kill = false) {
    if (this.current !== session) return;
    this.current = undefined;
    for (const pending of session.pending.values()) pending.reject(error);
    session.pending.clear();
    if (kill && session.child.pid && !session.child.killed) session.child.kill();
    session.clearCache();
  }

  async invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
    this.start();
    const session = this.current;
    if (!session) throw new Error("Amba backend is not running");
    const id = this.nextId++;
    const payload = JSON.stringify({ id, cmd, args }) + "\n";
    return new Promise((resolve, reject) => {
      session.pending.set(id, { resolve, reject });
      try {
        session.child.stdin.write(payload, err => {
          if (err) this.finish(session, err, true);
        });
      } catch (error) {
        this.finish(session, error instanceof Error ? error : new Error(String(error)), true);
      }
    });
  }

  stop(): void {
    if (this.current) this.finish(this.current, new Error("Amba backend stopped"), true);
  }

  private onData(session: Session, chunk: string): void {
    if (this.current !== session) return;
    session.buffer += chunk;
    let newline = session.buffer.indexOf("\n");
    while (newline >= 0 && this.current === session) {
      const line = session.buffer.slice(0, newline).trim();
      session.buffer = session.buffer.slice(newline + 1);
      if (line) this.handleLine(session, line);
      newline = session.buffer.indexOf("\n");
    }
  }

  private handleLine(session: Session, line: string): void {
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
    const pending = session.pending.get(message.id);
    if (!pending) {
      return;
    }
    session.pending.delete(message.id);
    if (message.ok) {
      pending.resolve(message.result);
      return;
    }
    pending.reject(new Error(message.error || "Backend command failed"));
  }
}
