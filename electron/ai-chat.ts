import { app, shell } from "electron";
import { spawn } from "node:child_process";
import { access, constants, stat } from "node:fs/promises";
import path from "node:path";
import type { BackendProcess } from "./backend-process.js";

async function codeExecutable() {
  if (process.platform === "win32" || process.platform === "darwin") {
    const installation = await app.getApplicationInfoForProtocol("vscode://");
    // Avoid the code.cmd shell wrapper when passing user-controlled filenames.
    return process.platform === "win32" ? installation.path :
      path.join(installation.path, "Contents", "Resources", "app", "bin", "code");
  }
  return "code";
}

export async function availableAiApps() {
  const codex = !!app.getApplicationNameForProtocol("codex://");
  const executable = await codeExecutable().catch(() => null);
  const candidates = executable === "code"
    ? (process.env.PATH ?? "").split(path.delimiter).filter(Boolean).map(dir => path.join(dir, "code"))
    : executable ? [executable] : [];
  for (const candidate of candidates) {
    try {
      await access(candidate, constants.X_OK);
      if ((await stat(candidate)).isFile()) return { codex, vscode: true };
    } catch { /* Continue looking on PATH. */ }
  }
  return { codex, vscode: false };
}

async function resolvePaths(backend: Pick<BackendProcess, "invoke">, paths: string[], folder: boolean): Promise<string[]> {
  const resolved = await backend.invoke("ai_paths", { folder, paths });
  if (!Array.isArray(resolved) || resolved.length !== paths.length ||
      !resolved.every(file => typeof file === "string" && path.isAbsolute(file))) {
    throw new Error("AI chat requires accessible filesystem paths");
  }
  return resolved;
}

export async function openAiChat(backend: Pick<BackendProcess, "invoke">, args: Record<string, unknown>) {
  const { app: target, folder, files: selected } = args;
  if ((target !== "vscode" && target !== "codex") ||
      (folder !== null && (typeof folder !== "string" || !folder)) ||
      !Array.isArray(selected) || !selected.every(file => typeof file === "string" && file) ||
      (!folder && !selected.length)) {
    throw new Error("Invalid AI chat request");
  }
  // The backend checks directories and files separately. Launch only after both succeed.
  const files = selected.length ? await resolvePaths(backend, selected, false) : [];
  const cwd = folder ? (await resolvePaths(backend, [folder], true))[0] : path.dirname(files[0]);
  if (target === "vscode") return openCodeChat(cwd, files);

  const url = new URL("codex://threads/new");
  url.searchParams.set("path", cwd);
  if (files.length) {
    // The prompt parameter pre-fills the composer. Quote filenames as data,
    // keeping even names with embedded newlines on a single line.
    url.searchParams.set("prompt", "Selected files:\n" + files.map(file => JSON.stringify(file)).join("\n") + "\n\n");
  }
  if (!app.getApplicationNameForProtocol("codex://")) {
    throw new Error("Install the Codex desktop app to open a chat.");
  }
  try {
    await shell.openExternal(url.href);
  } catch {
    throw new Error("Could not open Codex. Check the desktop app or try a smaller selection.");
  }
}

async function openCodeChat(cwd: string, files: string[]) {
  // No positional prompt: VS Code opens the composer with the files attached.
  const args = ["chat", ...files.flatMap(file => ["--add-file", file])];
  const windows = process.platform === "win32";
  try {
    const executable = await codeExecutable();
    await new Promise<void>((resolve, reject) => {
      const child = spawn(executable, args, {
        cwd, stdio: "ignore",
        env: { ...process.env, VSCODE_CWD: cwd, VSCODE_CLI: "1" },
      });
      child.once("error", reject);
      if (windows) {
        child.once("spawn", () => {
          child.unref();
          resolve();
        });
      } else {
        child.once("exit", code => code === 0 ? resolve() : reject());
      }
    });
  } catch (error) {
    if ((error as NodeJS.ErrnoException)?.code === "E2BIG") {
      throw new Error("Too many paths for VS Code Chat. Select fewer files or open their folder.");
    }
    throw new Error("Could not start VS Code Chat. Check that VS Code is installed and supports 'code chat'.");
  }
}
