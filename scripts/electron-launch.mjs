import { spawn } from "node:child_process";
import electron from "electron";
import { pathToFileURL } from "node:url";

export function launch(args, options) {
  // Use native Wayland for file drags into Nautilus. Electron detects the
  // session at startup unless the caller explicitly selects a display backend.
  const platform = process.env.OZONE_PLATFORM;
  const flags = process.platform === "linux" && platform && !args.some(a => a.startsWith("--ozone-platform"))
    ? [`--ozone-platform=${platform}`] : [];
  return spawn(electron, [".", "--no-sandbox", ...flags, ...args], options);
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const child = launch(process.argv.slice(2), { stdio: "inherit" });
  child.on("exit", code => process.exit(code ?? 1));
  process.on("SIGTERM", () => child.kill());
}
