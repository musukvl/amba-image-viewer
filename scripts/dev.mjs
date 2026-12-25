import { spawn } from "node:child_process";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import electron from "electron";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const vitePort = 1420;
const children = [];

function run(command, args, extraEnv = {}) {
  const child = spawn(command, args, {
    cwd: root,
    stdio: "inherit",
    env: { ...process.env, ...extraEnv },
    shell: process.platform === "win32" && command === "npx",
  });
  children.push(child);
  return child;
}

function waitForExit(child, label) {
  return new Promise((resolve, reject) => {
    child.on("exit", (code) => {
      if (code === 0) {
        resolve();
        return;
      }
      reject(new Error(`${label} failed`));
    });
  });
}

function waitForVite(port) {
  return new Promise((resolve) => {
    const tryOnce = () => {
      const socket = net.connect({ port, host: "127.0.0.1" }, () => {
        socket.end();
        resolve();
      });
      socket.on("error", () => {
        setTimeout(tryOnce, 150);
      });
    };
    tryOnce();
  });
}

await waitForExit(run("cargo", ["build", "--manifest-path", "backend/Cargo.toml"]), "cargo build");
await waitForExit(run("npx", ["tsc", "-p", "electron/tsconfig.json"]), "electron tsc");

run("npx", ["vite", "--port", String(vitePort), "--strictPort"]);
await waitForVite(vitePort);

const app = run(electron, [".", "--no-sandbox", "--ozone-platform=x11", ...process.argv.slice(2)], {
  VITE_DEV_SERVER_URL: `http://127.0.0.1:${vitePort}`,
  OZONE_PLATFORM: "x11",
});

function shutdown() {
  for (const child of children) {
    child.kill();
  }
  process.exit(0);
}

process.on("SIGINT", shutdown);
process.on("SIGTERM", shutdown);
app.on("exit", shutdown);
