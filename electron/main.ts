import { app, BrowserWindow, Menu, ipcMain, nativeImage } from "electron";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { BackendProcess } from "./backend-process.js";
import { allowMediaPath, handleMediaProtocol, registerMediaScheme } from "./media.js";
import { installLinuxDesktopIcon } from "./linux-desktop.js";
import { loadThumbnail } from "./thumbnails.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const backend = new BackendProcess();

app.commandLine.appendSwitch("ignore-gpu-blocklist");
app.commandLine.appendSwitch("enable-gpu-rasterization");
app.commandLine.appendSwitch("enable-webgl");
app.commandLine.appendSwitch("disable-gpu-sandbox");
if (process.platform === "linux" && process.env.OZONE_PLATFORM) {
  app.commandLine.appendSwitch("ozone-platform", process.env.OZONE_PLATFORM);
}
registerMediaScheme();
if (process.platform === "linux") {
  process.env.CHROME_DESKTOP = "amba.desktop";
}

function appIconPath(): string | undefined {
  const candidates = [
    path.join(process.resourcesPath, "icons", "icon.png"),
    path.join(app.getAppPath(), "backend", "icons", "icon.png"),
  ];
  return candidates.find((candidate) => nativeImage.createFromPath(candidate).isEmpty() === false);
}

function appIcon(): Electron.NativeImage | undefined {
  const iconPath = appIconPath();
  if (!iconPath) {
    return undefined;
  }
  const icon = nativeImage.createFromPath(iconPath);
  return icon.isEmpty() ? undefined : icon;
}

let mainWindow: BrowserWindow | null = null;
let positionWindow: BrowserWindow | null = null;

function createWindow(): BrowserWindow {
  const window = new BrowserWindow({
    title: "Amba",
    width: 1280,
    height: 800,
    minWidth: 860,
    minHeight: 520,
    backgroundColor: "#1b1b1b",
    autoHideMenuBar: true,
    icon: appIcon(),
    webPreferences: {
      preload: path.join(here, "preload.js"),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: false,
      webgl: true,
    },
  });

  const devServer = process.env.VITE_DEV_SERVER_URL;
  if (devServer) {
    void window.loadURL(devServer);
  } else {
    void window.loadFile(path.join(here, "../dist/index.html"));
  }
  return window;
}

function broadcast(eventName: string, payload: unknown): void {
  for (const window of BrowserWindow.getAllWindows()) {
    window.webContents.send(`amba:${eventName}`, payload);
  }
}

app.whenReady().then(() => {
  installLinuxDesktopIcon();
  backend.start();
  handleMediaProtocol();
  backend.on("folder-changed", (payload) => broadcast("folder-changed", payload));
  backend.on("folder-watch-error", (payload) => broadcast("folder-watch-error", payload));

  ipcMain.handle("amba:invoke", async (_event, cmd: string, args: Record<string, unknown>) => {
    if (cmd === "load_thumbnail") {
      const filePath = String(args.path ?? "");
      return loadThumbnail(backend, filePath);
    }
    if (cmd === "read_image_url") {
      const filePath = String(args.path ?? "");
      const resolved = String(await backend.invoke("read_image_path", { path: filePath }));
      return allowMediaPath(resolved);
    }
    if (cmd === "open_position_editor") {
      const paths = Array.isArray(args.paths) ? args.paths.map(String) : [];
      const folder = typeof args.folder === "string" ? args.folder : "";
      const lastLatitude =
        typeof args.lastLatitude === "number" ? String(args.lastLatitude) : "";
      const lastLongitude =
        typeof args.lastLongitude === "number" ? String(args.lastLongitude) : "";
      if (positionWindow && !positionWindow.isDestroyed()) {
        positionWindow.focus();
        return null;
      }
      positionWindow = new BrowserWindow({
        title: "Set position",
        width: 900,
        height: 680,
        minWidth: 640,
        minHeight: 420,
        backgroundColor: "#1b1b1b",
        autoHideMenuBar: true,
        parent: mainWindow ?? undefined,
        icon: appIcon(),
        webPreferences: {
          preload: path.join(here, "preload.js"),
          contextIsolation: true,
          nodeIntegration: false,
          sandbox: false,
          webgl: true,
        },
      });
      const query = new URLSearchParams({
        editor: "position",
        paths: JSON.stringify(paths),
        folder,
        lastLatitude,
        lastLongitude,
      }).toString();
      const devServer = process.env.VITE_DEV_SERVER_URL;
      if (devServer) {
        void positionWindow.loadURL(`${devServer}?${query}`);
      } else {
        void positionWindow.loadFile(path.join(here, "../dist/index.html"), {
          query: {
            editor: "position",
            paths: JSON.stringify(paths),
            folder,
            lastLatitude,
            lastLongitude,
          },
        });
      }
      positionWindow.on("closed", () => {
        positionWindow = null;
      });
      return null;
    }
    if (cmd === "position_editor_done") {
      const saved = Boolean(args.saved);
      const message = typeof args.message === "string" ? args.message : "";
      if (saved) {
        broadcast("position-saved", {
          message,
          paths: Array.isArray(args.paths) ? args.paths.map(String) : [],
          latitude: typeof args.latitude === "number" ? args.latitude : null,
          longitude: typeof args.longitude === "number" ? args.longitude : null,
        });
      }
      if (positionWindow && !positionWindow.isDestroyed()) {
        positionWindow.close();
      }
      return null;
    }
    if (cmd === "gpu_status") {
      return {
        hardwareAcceleration: !app.commandLine.hasSwitch("disable-gpu"),
        features: app.getGPUFeatureStatus(),
        electronThumbnails: typeof nativeImage.createThumbnailFromPath === "function",
      };
    }
    return backend.invoke(cmd, args);
  });

  Menu.setApplicationMenu(null);
  const window = createWindow();
  mainWindow = window;
  window.webContents.once("did-finish-load", () => {
    console.log("Amba GPU status", app.getGPUFeatureStatus());
    console.log(
      "Electron OS thumbnails",
      typeof nativeImage.createThumbnailFromPath === "function" ? "available" : "unavailable",
    );
  });

  app.on("activate", () => {
    if (BrowserWindow.getAllWindows().length === 0) {
      createWindow();
    }
  });
});

app.on("window-all-closed", () => {
  backend.stop();
  if (process.platform !== "darwin") {
    app.quit();
  }
});
