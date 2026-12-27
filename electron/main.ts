import { app, BrowserWindow, Menu, ipcMain, nativeImage, shell } from "electron";
import { stat } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { shellSettings } from "./settings.js";
import { BackendProcess } from "./backend-process.js";
import { showWindowsChooser } from "./windows-chooser.js";
import { allowMediaPath, handleMediaProtocol, registerMediaScheme } from "./media.js";
import { installLinuxDesktopIcon } from "./linux-desktop.js";
import { electronThumbnailsAvailable, loadThumbnail } from "./thumbnails.js";
import { viewerReads } from "./viewer-reads.js";
import { PositionCache } from "./position-cache.js";
import { parseLaunch } from "./launch.js";

const launch = parseLaunch(process.argv, Boolean(process.defaultApp));
if (launch.version) {
  console.log(app.getVersion());
  process.exit(0);
}
const here = path.dirname(fileURLToPath(import.meta.url));
const backend = new BackendProcess();

app.commandLine.appendSwitch("ignore-gpu-blocklist");
app.commandLine.appendSwitch("enable-gpu-rasterization");
app.commandLine.appendSwitch("enable-webgl");
app.commandLine.appendSwitch("disable-gpu-sandbox");
if (process.platform === "linux" && process.env.OZONE_PLATFORM) {
  app.commandLine.appendSwitch("ozone-platform", process.env.OZONE_PLATFORM);
}
// XWayland can report one-second GLX refresh intervals. Keep Chromium's
// frame limiter but avoid blocking viewer frames on that driver estimate.
if (process.platform === "linux" && process.env.WAYLAND_DISPLAY &&
    app.commandLine.getSwitchValue("ozone-platform") === "x11") {
  app.commandLine.appendSwitch("disable-gpu-vsync");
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
  return candidates.find(
    (candidate) => nativeImage.createFromPath(candidate).isEmpty() === false,
  );
}

function versionedMediaUrl(url: string, revision: unknown) {
  return revision ? url + "?v=" + encodeURIComponent(String(revision)) : url;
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

  mainWindow = window;
  window.once("closed", () => {
    if (mainWindow === window) mainWindow = null;
  });
  window.webContents.setWindowOpenHandler(({ url }) => {
    if (!url.startsWith("https://www.google.com/maps/search/?api=1&query=")) {
      return { action: "allow" };
    }
    void shell.openExternal(url).catch((error) => console.error("Could not open Google Maps", error));
    return { action: "deny" };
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
  const settings = shellSettings(app.getPath("appData"));
  let watching = Promise.resolve();
  const positions = new PositionCache();
  handleMediaProtocol();
  backend.on("folder-changed", (payload) => broadcast("folder-changed", payload));
  backend.on("folder-watch-error", (payload) => broadcast("folder-watch-error", payload));

  ipcMain.handle("amba:invoke", async (_event, cmd: string, args: Record<string, unknown>) => {
    if (cmd === "load_shell_settings") {
      return { ...await settings.load(), launchPath: launch.launchPath };
    }
    if (cmd === "save_shell_state") {
      return settings.save(args);
    }
    if (cmd === "watch_folder") {
      // Rust runs commands concurrently but the desktop owns only one active watch.
      const next = watching.then(() => backend.invoke(cmd, args));
      watching = next.then(
        () => {},
        () => {},
      );
      return next;
    }
    if (cmd === "load_thumbnail") {
      const filePath = String(args.path ?? "");
      const thumb = await loadThumbnail(backend, filePath);
      return thumb.url
        ? { ...thumb, url: versionedMediaUrl(thumb.url, args.revision) }
        : thumb;
    }
    if (cmd === "open_default") {
      // Resolve SMB addresses to native paths and open the original, never a cached preview.
      const file = await backend.invoke("local_path", { path: args.path });
      if (typeof file !== "string" || !path.isAbsolute(file) || !(await stat(file)).isFile()) {
        throw new Error("Open requires an accessible file");
      }
      const error = await shell.openPath(file);
      if (error) throw new Error(error);
      return;
    }
    if (cmd === "open_with") {
      if (process.platform !== "win32") return backend.invoke(cmd, { path: args.path });
      const owner = BrowserWindow.fromWebContents(_event.sender);
      if (!owner || owner.isDestroyed()) throw new Error("The viewer window has closed");
      backend.start();
      return showWindowsChooser(owner.getNativeWindowHandle(), backend.pid, (handle) =>
        backend.invoke(cmd, { path: args.path, owner: handle }),
      );
    }
    if (cmd === "read_image_url") {
      const filePath = String(args.path ?? "");
      const resolved = String(await backend.invoke("read_image_path", { path: filePath }));
      const url = allowMediaPath(resolved, "preview");
      return versionedMediaUrl(url, args.revision);
    }
    if (cmd === "open_folder" || cmd === "folder_geo_points") {
      const folder = String(args.path);
      const showHidden = args.showHidden === true;
      const accept = positions.startScan(folder, showHidden);
      const result = await backend.invoke(cmd, args);
      const listing = cmd === "open_folder" ? result as { path: string; geo?: { points: unknown; needsScan: boolean } } : null;
      const canonical = listing?.path ?? folder;
      const points = listing ? listing.geo?.points : result;
      const update = canonical === folder ? accept : positions.startScan(canonical, showHidden);
      if (Array.isArray(points) && update(points, listing?.geo?.needsScan)) {
        positionWindow?.webContents.send("amba:nearby-positions", { folder: canonical, showHidden, points });
      }
      return result;
    }
    if (cmd === "position_editor_points") {
      return positions.points(String(args.folder), args.showHidden === true);
    }
    if (cmd === "position_editor_pick") {
      const { latitude, longitude } = args;
      if (typeof latitude === "number" && Math.abs(latitude) <= 90 &&
          typeof longitude === "number" && Math.abs(longitude) <= 180) {
        positions.pick(String(args.folder), args.showHidden === true, { latitude, longitude });
      }
      return null;
    }
    if (cmd === "open_position_editor") {
      const paths = Array.isArray(args.paths) ? args.paths.map(String) : [];
      const folder = typeof args.folder === "string" ? args.folder : "";
      const showHidden = String(args.showHidden === true);
      const photo = args.photo as { path: string; name: string; latitude: number; longitude: number } | undefined;
      const { center, selected, picked, needsScan } = positions.view(folder, args.showHidden === true, paths, photo);
      if (positionWindow && !positionWindow.isDestroyed()) {
        positionWindow.focus();
        return null;
      }
      if (!mainWindow || mainWindow.isDestroyed() || mainWindow.webContents !== _event.sender) {
        throw new Error("The viewer window has closed");
      }
      const editor = new BrowserWindow({
        title: "Set position",
        width: 900,
        height: 680,
        minWidth: 640,
        minHeight: 420,
        backgroundColor: "#1b1b1b",
        autoHideMenuBar: true,
        parent: mainWindow,
        icon: appIcon(),
        webPreferences: {
          preload: path.join(here, "preload.js"),
          contextIsolation: true,
          nodeIntegration: false,
          sandbox: false,
          webgl: true,
        },
      });
      positionWindow = editor;
      const params = {
        editor: "position",
        paths: JSON.stringify(paths),
        folder,
        showHidden,
        lastLatitude: String(center?.latitude ?? ""),
        lastLongitude: String(center?.longitude ?? ""),
        selected: JSON.stringify(selected ?? null),
        lookup: String(!selected && needsScan !== false),
        folderPick: JSON.stringify(picked ?? null),
      };
      const devServer = process.env.VITE_DEV_SERVER_URL;
      if (devServer) {
        void positionWindow.loadURL(`${devServer}?${new URLSearchParams(params)}`);
      } else {
        void positionWindow.loadFile(path.join(here, "../dist/index.html"), {
          query: params,
        });
      }
      editor.once("closed", () => {
        if (positionWindow === editor) positionWindow = null;
      });
      return null;
    }
    if (cmd === "position_editor_done" || cmd === "position_editor_progress") {
      const saved = Boolean(args.saved);
      const message = typeof args.message === "string" ? args.message : "";
      if (saved) {
        broadcast("position-saved", {
          folder: String(args.folder ?? ""),
          message,
          paths: Array.isArray(args.paths) ? args.paths.map(String) : [],
          latitude: typeof args.latitude === "number" ? args.latitude : null,
          longitude: typeof args.longitude === "number" ? args.longitude : null,
        });
      }
      if (cmd === "position_editor_done" && positionWindow && !positionWindow.isDestroyed()) {
        positionWindow.close();
      }
      return null;
    }
    if (cmd === "gpu_status") {
      return {
        hardwareAcceleration: !app.commandLine.hasSwitch("disable-gpu"),
        features: app.getGPUFeatureStatus(),
        electronThumbnails: electronThumbnailsAvailable(),
      };
    }
    if (process.platform === "win32" &&
        ["set_photo_positions", "rename_path", "delete_paths", "move_paths", "copy_paths"].includes(cmd)) {
      return viewerReads.change(() => backend.invoke(cmd, args));
    }
    return backend.invoke(cmd, args);
  });

  Menu.setApplicationMenu(null);
  const window = createWindow();
  window.webContents.once("did-finish-load", () => {
    console.log("Amba GPU status", app.getGPUFeatureStatus());
    console.log(
      "Electron OS thumbnails",
      electronThumbnailsAvailable() ? "available" : "unavailable",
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
