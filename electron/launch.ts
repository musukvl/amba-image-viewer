import path from "node:path";
import { fileURLToPath } from "node:url";

export function parseLaunch(argv: string[], defaultApp: boolean) {
  // Electron's development launcher inserts the application directory before our args.
  const args = argv.slice(defaultApp ? 2 : 1);
  let options = true;
  for (const arg of args) {
    if (options && arg === "--") {
      options = false;
      continue;
    }
    if (options && arg === "--version") return { version: true } as const;
    if (!arg || (options && arg.startsWith("-"))) continue;
    const launchPath = /^file:/i.test(arg)
      ? fileURLToPath(arg)
      : /^(?:smb|onedrive):\/\//i.test(arg) ? arg : path.resolve(arg);
    return { version: false, launchPath } as const;
  }
  return { version: false, launchPath: undefined } as const;
}
