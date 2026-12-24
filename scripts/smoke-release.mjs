import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const folder = process.argv[2] || "/tmp/amba-smoke-release";
const binary = path.join(
  root,
  "backend",
  "target",
  "release",
  process.platform === "win32" ? "amba-backend.exe" : "amba-backend",
);

function writeSmokeJpeg(dir) {
  fs.mkdirSync(dir, { recursive: true });
  const jpeg = path.join(dir, "smoke.jpg");
  if (!fs.existsSync(jpeg)) {
    fs.writeFileSync(
      jpeg,
      Buffer.from(
        "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAP//////////////////////////////////////////////////////////////////////////////////////wgALCAABAAEBAREA/8QAFBABAAAAAAAAAAAAAAAAAAAAAP/aAAgBAQABPxA=",
        "base64",
      ),
    );
  }
  return jpeg;
}

class BackendClient {
  constructor(child) {
    this.child = child;
    this.nextId = 1;
    this.pending = new Map();
    this.buffer = "";
    child.stdout.setEncoding("utf8");
    child.stdout.on("data", (chunk) => this.onData(chunk));
  }

  onData(chunk) {
    this.buffer += chunk;
    let newline = this.buffer.indexOf("\n");
    while (newline >= 0) {
      const line = this.buffer.slice(0, newline).trim();
      this.buffer = this.buffer.slice(newline + 1);
      if (line) {
        const message = JSON.parse(line);
        if (typeof message.id === "number" && this.pending.has(message.id)) {
          const pending = this.pending.get(message.id);
          this.pending.delete(message.id);
          if (message.ok) {
            pending.resolve(message.result);
          } else {
            pending.reject(new Error(message.error || "backend failed"));
          }
        }
      }
      newline = this.buffer.indexOf("\n");
    }
  }

  invoke(cmd, args = {}) {
    const id = this.nextId++;
    this.child.stdin.write(`${JSON.stringify({ id, cmd, args })}\n`);
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
    });
  }
}

if (!fs.existsSync(path.join(root, "dist", "index.html"))) {
  throw new Error("Production frontend missing. Run npm run build first.");
}
if (!fs.existsSync(path.join(root, "dist-electron", "main.js"))) {
  throw new Error("Production Electron shell missing. Run npm run build first.");
}
if (!fs.existsSync(binary)) {
  throw new Error(`Release backend missing: ${binary}`);
}

const jpeg = writeSmokeJpeg(folder);
const backend = spawn(binary, [], { stdio: ["pipe", "pipe", "inherit"] });
const client = new BackendClient(backend);

try {
  const listed = await client.invoke("open_folder", { path: folder, showHidden: false });
  if (!listed.entries.some((entry) => entry.path === jpeg || entry.name === "smoke.jpg")) {
    throw new Error("Smoke folder did not list the test JPEG");
  }
  const imagePath = await client.invoke("read_image_path", { path: jpeg });
  if (!imagePath) {
    throw new Error("Release backend could not open the smoke JPEG");
  }
} finally {
  backend.kill();
}

const electronBin = path.join(root, "node_modules", ".bin", process.platform === "win32" ? "electron.cmd" : "electron");
const electron = spawn(electronBin, [".", "--no-sandbox"], {
  cwd: root,
  stdio: ["ignore", "pipe", "pipe"],
  env: { ...process.env },
});

let output = "";
electron.stdout.setEncoding("utf8");
electron.stderr.setEncoding("utf8");
electron.stdout.on("data", (chunk) => {
  output += chunk;
});
electron.stderr.on("data", (chunk) => {
  output += chunk;
});

const started = Date.now();
while (Date.now() - started < 15000) {
  if (output.includes("Amba GPU status")) {
    break;
  }
  if (electron.exitCode != null) {
    throw new Error(`Electron exited before the window loaded:\n${output}`);
  }
  await new Promise((resolve) => setTimeout(resolve, 150));
}

if (!output.includes("Amba GPU status")) {
  electron.kill();
  throw new Error(`Electron window did not finish loading:\n${output}`);
}

await new Promise((resolve) => setTimeout(resolve, 1000));
if (electron.exitCode != null) {
  throw new Error("Electron window disappeared after the production viewer started");
}
electron.kill();
console.log("Release smoke test passed");
