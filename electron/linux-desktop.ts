import { app } from "electron";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const DESKTOP_ID = "amba-image-viewer";
const STARTUP_WM_CLASS = "Amba";
const ICON_SIZES = [16, 32, 48, 64, 128, 256, 512] as const;

function dataHome(): string {
  return process.env.XDG_DATA_HOME || path.join(os.homedir(), ".local", "share");
}

function quote(value: string): string {
  return /\s/.test(value) ? `"${value}"` : value;
}

function desktopEntry(appRoot: string, iconPath: string): string {
  const exec = [
    "env",
    "OZONE_PLATFORM=x11",
    process.execPath,
    appRoot,
    "--no-sandbox",
    "--disable-gpu-sandbox",
    "--ozone-platform=x11",
  ]
    .map(quote)
    .join(" ");

  return `[Desktop Entry]
Type=Application
Version=1.0
Name=Amba
Comment=Image-first file manager
Exec=${exec}
Path=${appRoot}
Icon=${iconPath}
Terminal=false
Categories=Graphics;Photography;
StartupNotify=true
StartupWMClass=${STARTUP_WM_CLASS}
`;
}

function writeIfChanged(filePath: string, contents: string | Buffer): void {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  const next = typeof contents === "string" ? Buffer.from(contents) : contents;
  if (fs.existsSync(filePath) && fs.readFileSync(filePath).equals(next)) {
    return;
  }
  fs.writeFileSync(filePath, contents);
}

export function installLinuxDesktopIcon(): void {
  if (process.platform !== "linux" || app.isPackaged) {
    return;
  }

  const appRoot = app.getAppPath();
  const sourceIcon = path.join(appRoot, "backend", "icons", "icon.png");
  if (!fs.existsSync(sourceIcon)) {
    return;
  }

  const share = dataHome();
  for (const size of ICON_SIZES) {
    const sized = path.join(appRoot, "backend", "icons", `${size}x${size}.png`);
    const bytes = fs.readFileSync(fs.existsSync(sized) ? sized : sourceIcon);
    const iconDir = path.join(share, "icons", "hicolor", `${size}x${size}`, "apps");
    writeIfChanged(path.join(iconDir, `${DESKTOP_ID}.png`), bytes);
    writeIfChanged(path.join(iconDir, "amba.png"), bytes);
  }

  const desktop = desktopEntry(appRoot, sourceIcon);
  writeIfChanged(path.join(share, "applications", `${DESKTOP_ID}.desktop`), desktop);
  writeIfChanged(path.join(share, "applications", "amba.desktop"), desktop);
  writeIfChanged(path.join(share, "applications", "Amba.desktop"), desktop);
  spawnSync("update-desktop-database", [path.join(share, "applications")], { stdio: "ignore" });
  spawnSync("gtk-update-icon-cache", ["-f", "-t", path.join(share, "icons", "hicolor")], {
    stdio: "ignore",
  });
}
