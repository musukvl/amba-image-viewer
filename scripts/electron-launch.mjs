import { spawn } from "node:child_process";
import electron from "electron";
import { pathToFileURL } from "node:url";

export function launch(args, options) {
  // Electron selects Ozone before main.ts runs. Match the desktop launcher on
  // Linux with XWayland while leaving Wayland-only sessions and overrides alone.
  const platform = process.env.OZONE_PLATFORM || (process.env.DISPLAY && "x11");
  const flags = process.platform === "linux" && platform && !args.some(a => a.startsWith("--ozone-platform"))
    ? [`--ozone-platform=${platform}`] : [];
  return spawn(electron, [".", "--no-sandbox", ...flags, ...args], options);
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const child = launch(process.argv.slice(2), { stdio: "inherit" });
  child.on("exit", code => process.exit(code ?? 1));
  process.on("SIGTERM", () => child.kill());
}
