// Local verification only. Every run gets a private scratch area and its own logs.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
process.chdir(root);
fs.mkdirSync("reports", { recursive: true, mode: 0o700 });
const reports = fs.mkdtempSync(path.resolve("reports", "local-" + new Date().toISOString().replaceAll(":", "-") + "-"));
const log = path.join(reports, "verification.log");
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "amba-check-"));
const env = { ...process.env, TMPDIR: scratch, TMP: scratch, TEMP: scratch };
for (const key of ["AMBA_TEST_SHARE", "AMBA_BENCH_FOLDER", "VITE_DEV_SERVER_URL", "AMBA_GUI_EXECUTABLE"]) delete env[key];
const desktop = {
  ...env, HOME: scratch, ...(process.platform === "win32" ? {} : { USERPROFILE: scratch }), AMBA_CONFIG_DIR: path.join(scratch, "settings"),
  XDG_CONFIG_HOME: path.join(scratch, "config"), XDG_CACHE_HOME: path.join(scratch, "cache"),
  XDG_DATA_HOME: path.join(scratch, "data"), AMBA_TEST_REPORT_DIR: reports,
};
delete desktop.WAYLAND_DISPLAY;

function record(text) {
  fs.appendFileSync(log, text + "\n", { mode: 0o600 });
  console.log(text);
}

function check(command, args, environment = env) {
  record("$ " + [command, ...args].join(" "));
  const fd = fs.openSync(log, "a");
  try {
    const run = spawnSync(command, args, {
      env: environment, stdio: ["ignore", fd, fd], timeout: 20 * 60 * 1000,
    });
    if (run.error) throw run.error;
    if (run.status !== 0) throw new Error(command + " failed (" + (run.signal ?? run.status) + ")");
  } finally {
    fs.closeSync(fd);
  }
}

function gui(script, ...args) {
  const cmd = [process.execPath, "scripts/" + script, ...args];
  if (process.platform === "linux") {
    check("xvfb-run", ["-a", "-s", "-screen 0 1600x1000x24", ...cmd], desktop);
  } else {
    check(cmd[0], cmd.slice(1), desktop);
  }
}

try {
  record(new Date().toISOString() + " · " + os.type() + " " + os.release() + " " + os.arch());
  record("Logs in " + reports);
  record("Node " + process.version + " · Amba " + JSON.parse(fs.readFileSync("package.json")).version);
  check("git", ["rev-parse", "HEAD"]);
  check("git", ["status", "--short", "--branch"]);
  check("rustc", ["--version"]);
  check("cargo", ["--version"]);
  check(process.execPath, [process.env.npm_execpath, "--version"]);
  check("cargo", ["test", "--locked", "--manifest-path", "backend/Cargo.toml"]);
  const tsc = "node_modules/typescript/bin/tsc";
  check(process.execPath, [tsc, "--noEmit"]);
  check(process.execPath, [tsc, "-p", "electron/tsconfig.json", "--noEmit"]);
  check(process.execPath, [process.env.npm_execpath, "test"]);
  check(process.execPath, [process.env.npm_execpath, "run", "build"]);
  gui("smoke-release.mjs", path.join(scratch, "smoke"));
  gui("gui-regressions.mjs");
  record("Local checks passed. Record installed packages and real storage checks separately.");
} catch (error) {
  console.error(fs.readFileSync(log, "utf8").split("\n").slice(-22).join("\n"));
  record("FAILED · " + error.message);
  process.exitCode = 1;
} finally {
  fs.rmSync(scratch, { recursive: true, force: true, maxRetries: 3 });
}
