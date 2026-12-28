import path from "node:path";
import { fileURLToPath } from "node:url";

export function parseLaunch(argv: string[], defaultApp: boolean) {
  // Debugger flags may precede the application directory in development.
  let skipApp = defaultApp;
  let options = true;
  for (const arg of argv.slice(1)) {
    if (options && arg === "--") {
      options = false;
      continue;
    }
    if (options && arg === "--version") return { version: true } as const;
    if (!arg || (options && arg.startsWith("-"))) continue;
    if (skipApp) {
      skipApp = false;
      continue;
    }
    const launchPath = /^file:/i.test(arg)
      ? fileURLToPath(arg)
      : /^(?:smb|onedrive):\/\//i.test(arg) ? arg : path.resolve(arg);
    return { version: false, launchPath } as const;
  }
  return { version: false, launchPath: undefined } as const;
}
