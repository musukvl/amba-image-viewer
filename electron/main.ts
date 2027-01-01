import { app, BrowserWindow, clipboard, ClipboardItem, dialog, Menu, ipcMain, nativeImage, shell } from "electron";
import { stat } from "node:fs/promises";
import { statSync } from "node:fs";
import { spawnSync } from "node:child_process";
import path from "node:path";
import { acceptsCommand, commands, externalMapLink, LiveWindow, viewerEntry, type Role } from "./window-policy.js";
import { fileURLToPath, pathToFileURL } from "node:url";
import { shellSettings } from "./settings.js";
import { BackendProcess } from "./backend-process.js";
import { showWindowsChooser } from "./windows-chooser.js";
import { allowMediaPath, handleMediaProtocol, registerMediaScheme } from "./media.js";
import { installLinuxDesktopIcon } from "./linux-desktop.js";
import { electronThumbnailsAvailable, loadThumbnail } from "./thumbnails.js";
import { viewerReads } from "./viewer-reads.js";
import { PositionCache } from "./position-cache.js";
import { parseLaunch } from "./launch.js";
import { availableAiApps, openAiChat } from "./ai-chat.js";

const launch = parseLaunch(process.argv, Boolean(process.defaultApp));
if (launch.version) {
  console.log(app.getVersion());
  process.exit(0);
}
const here = path.dirname(fileURLToPath(import.meta.url));
const backend = new BackendProcess();
const renderOnly = launch.render && !statSync(launch.launchPath, { throwIfNoEntry: false })?.isDirectory();

if (renderOnly) {
  // Linux chooses its display backend before loading this module. Start the
  // renderer with the headless platform even when launched from a desktop.
  if (process.platform === "linux" && app.commandLine.getSwitchValue("ozone-platform") !== "headless") {
    const args = process.argv.slice(1).filter(arg => !arg.startsWith("--ozone-platform="));
    const child = spawnSync(process.execPath, ["--ozone-platform=headless", "--disable-gpu", ...args],
      { stdio: "inherit" });
    if (child.error) console.error(child.error.message);
    process.exit(child.status ?? 1);
  }
  app.disableHardwareAcceleration();
} else {
  app.commandLine.appendSwitch("ignore-gpu-blocklist");
  app.commandLine.appendSwitch("enable-gpu-rasterization");
  app.commandLine.appendSwitch("enable-webgl");
  if (process.platform === "linux" && process.env.OZONE_PLATFORM) {
    app.commandLine.appendSwitch("ozone-platform", process.env.OZONE_PLATFORM);
  }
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

const viewer = new LiveWindow<BrowserWindow>();
const positionEditor = new LiveWindow<BrowserWindow>();

const entry = viewerEntry(
  app.isPackaged,
  pathToFileURL(path.join(here, "../dist/index.html")).href,
  process.env.VITE_DEV_SERVER_URL,
);

function preferences(role: Role): Electron.WebPreferences {
  const home = app.getPath("home");
  const events = role === "viewer"
    ? ["folder-changed", "folder-watch-error", "position-saved"]
    : ["nearby-positions"];
  const bootstrap = { entry, home, root: path.parse(home).root, commands: commands[role], events };
  return {
    preload: path.join(here, "preload.cjs"),
    contextIsolation: true,
    nodeIntegration: false,
    sandbox: true,
    webgl: true,
    additionalArguments: ["--amba-bootstrap=" + encodeURIComponent(JSON.stringify(bootstrap))],
  };
}

function restrictWindow(window: BrowserWindow) {
  window.webContents.on("will-frame-navigate", event => event.preventDefault());
  window.webContents.on("will-redirect", event => event.preventDefault());
  window.webContents.setWindowOpenHandler(({ url }) => {
    if (externalMapLink(url)) {
      void shell.openExternal(url).catch(error => console.error("Could not open map link", error));
    }
    return { action: "deny" };
  });
}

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
    webPreferences: preferences("viewer"),
  });

  viewer.register(window);
  restrictWindow(window);
  void window.loadURL(entry);
  return window;
}

function broadcast(eventName: string, payload: unknown): void {
  for (const window of BrowserWindow.getAllWindows()) {
    window.webContents.send(`amba:${eventName}`, payload);
  }
}

function finishRender(output?: string, error?: string) {
  backend.stop();
  if (output) console.log(output);
  else console.error(error || "Could not render the JPEG.");
  app.exit(output ? 0 : 1);
}

app.whenReady().then(() => {
  if (!renderOnly) installLinuxDesktopIcon();
  const settings = shellSettings(app.getPath("appData"));
  let watching = Promise.resolve();
  const positions = new PositionCache();
  const gnomeFiles = 'electron application/osclipboard;format="x-special/gnome-copied-files"';
  let publishedCut: string | undefined;
  let cutSequence = 0;
  let dragId = 0;
  let preparedDrag: { id: number; sender: number; files: string[] } | undefined;
  const dragIcon = appIcon()?.resize({ width: 32, height: 32 });
  handleMediaProtocol();
  backend.on("folder-changed", (payload) => broadcast("folder-changed", payload));
  backend.on("folder-watch-error", (payload) => broadcast("folder-watch-error", payload));

  async function invoke(_event: Electron.IpcMainInvokeEvent, cmd: string, args: Record<string, unknown>) {
    const sender = BrowserWindow.fromWebContents(_event.sender);
    const role = sender && (sender === viewer.current ? (renderOnly ? "render" : "viewer")
      : sender === positionEditor.current ? "editor" : null);
    const frame = _event.senderFrame;
    if (!role || !frame || frame !== _event.sender.mainFrame ||
        !acceptsCommand(role, frame.url, entry, cmd) ||
        !args || typeof args !== "object" || Array.isArray(args)) {
      throw new Error("Unauthorized desktop request");
    }
    if (role === "render") {
      if (cmd === "render_done") {
        finishRender(args.output as string, args.error as string);
        return;
      }
      if (cmd === "prepare_render" || cmd === "render_jpg") args = { ...args, path: launch.launchPath };
    }
    if (cmd === "load_shell_settings") {
      return { ...await settings.load(), launchPath: launch.launchPath };
    }
    if (cmd === "save_shell_state") {
      return settings.save(args);
    }
    if (cmd === "prepare_file_drag") {
      // Rust checks the storage capabilities and expands photoshots just like Copy.
      // The mouse may have been released while waiting for a slow directory.
      const id = ++dragId;
      preparedDrag = undefined;
      const files = await backend.invoke(cmd, { paths: args.paths }) as string[];
      if (id !== dragId || _event.sender.isDestroyed()) return null;
      if (!files.length || !files.every(file => path.isAbsolute(file))) throw new Error("Cannot drag these files");
      preparedDrag = { id, sender: _event.sender.id, files };
      return { id, files };
    }
    if (cmd === "start_file_drag") {
      const drag = preparedDrag;
      if (!drag || drag.id !== args.id || drag.sender !== _event.sender.id) return;
      preparedDrag = undefined;
      if (!dragIcon || dragIcon.isEmpty()) throw new Error("Missing file drag icon");
      _event.sender.startDrag({ file: drag.files[0], files: drag.files, icon: dragIcon });
      return;
    }
    if (cmd === "cut_clipboard_files") {
      if (process.platform !== "linux") throw new Error("System cut unavailable");
      // text/uri-list alone requests a copy. Nautilus needs the operation
      // followed by the physical file URLs, one per line.
      const paths = await backend.invoke(cmd, { paths: args.paths, children: args.children }) as string[];
      if (!paths.length) throw new Error("No files to cut");
      const data = ["cut", ...paths.map(p => pathToFileURL(p).href)].join("\n");
      await clipboard.write([new ClipboardItem({ [gnomeFiles]: new Blob([data]) })]);
      publishedCut = data;
      return ++cutSequence;
    }
    if (process.platform === "linux" && cmd === "check_clipboard_cut") {
      if (!publishedCut || (args.sequence !== undefined && args.sequence !== cutSequence)) return false;
      // Nautilus clears the clipboard after a move. Never clear a newer selection.
      const sequence = cutSequence;
      const item = (await clipboard.read()).find(entry => entry.types.includes(gnomeFiles));
      const data = item && await (await item.getType(gnomeFiles)).text();
      if (sequence !== cutSequence || !publishedCut) return false;
      const current = data === publishedCut;
      if (current && args.clear === true) clipboard.clear();
      if (!current || args.clear === true) publishedCut = undefined;
      return current;
    }
    if (cmd === "save_crop" || cmd === "render_jpg") {
      const { path, revision, profile, recipe, jpeg } = args;
      if (!(jpeg instanceof ArrayBuffer) || !sender) throw new Error("Missing rendered JPEG");
      const request = { path, revision, profile, recipe, jpeg: Buffer.from(jpeg).toString("base64") };
      const result = await backend.invoke(cmd, request) as { conflict?: { name: string; revision: string } };
      if (!result.conflict) return result;
      if (role === "render") {
        if (!launch.force) throw new Error(`${result.conflict.name} already exists. Use --force to replace it.`);
        return backend.invoke(cmd, { ...request, replace: result.conflict.revision });
      }
      // Only a native confirmation can authorize replacing this exact revision.
      const choice = await dialog.showMessageBox(sender, {
        type: "warning", buttons: ["Cancel", "Replace"], defaultId: 0, cancelId: 0,
        message: `Replace ${result.conflict.name}?`,
        detail: "The existing JPEG will be replaced with this crop.",
      });
      if (choice.response !== 1) return null;
      return backend.invoke(cmd, { ...request, replace: result.conflict.revision });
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
      const size = args.size === 256 || args.size === 512 || args.size === 1024 ? args.size : undefined;
      const thumb = await loadThumbnail(backend, filePath, size);
      return thumb.url
        ? { ...thumb, url: versionedMediaUrl(thumb.url, args.revision) }
        : thumb;
    }
    if (cmd === "available_ai_apps") return availableAiApps();
    if (cmd === "open_ai_chat") return openAiChat(backend, args);
    if (cmd === "open_default" || cmd === "open_in_file_manager") {
      // Resolve storage addresses to native paths and verify the target just before opening it.
      const target = await backend.invoke("local_path", { path: args.path });
      if (typeof target !== "string" || !path.isAbsolute(target)) {
        throw new Error("Open requires an absolute filesystem path");
      }
      const folder = cmd === "open_in_file_manager" && args.isDir === true;
      const info = await stat(target).catch(() => null);
      if (!(folder ? info?.isDirectory() : info?.isFile())) {
        throw new Error(folder ? "The folder is no longer accessible" : "Open requires an accessible file");
      }
      if (cmd === "open_in_file_manager" && !folder) {
        return shell.showItemInFolder(target);
      }
      const error = await shell.openPath(target);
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
        positionEditor.current?.webContents.send("amba:nearby-positions", { folder: canonical, showHidden, points });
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
      const positionWindow = positionEditor.current;
      if (positionWindow) {
        positionWindow.focus();
        return null;
      }
      const mainWindow = viewer.current;
      if (!mainWindow || mainWindow.webContents !== _event.sender) {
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
        webPreferences: preferences("editor"),
      });
      positionEditor.register(editor);
      restrictWindow(editor);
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
      void editor.loadURL(entry + "?" + new URLSearchParams(params));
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
      if (cmd === "position_editor_done" && sender === positionEditor.current) {
        positionEditor.current?.close();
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
        ["set_photo_positions", "set_jpeg_rating", "rename_path", "delete_paths", "move_paths", "copy_paths"].includes(cmd)) {
      return viewerReads.change(() => backend.invoke(cmd, args));
    }
    return backend.invoke(cmd, args);
  }

  ipcMain.handle("amba:invoke", renderOnly
    ? (...args: Parameters<typeof invoke>) => invoke(...args).catch(error => finishRender(undefined, error.message))
    : invoke);

  Menu.setApplicationMenu(null);
  if (renderOnly) {
    // Use the same Chromium image decoder and canvas as Edit without starting the gallery.
    const worker = new BrowserWindow({ show: false, webPreferences: preferences("render") });
    viewer.register(worker);
    restrictWindow(worker);
    worker.webContents.once("render-process-gone", (_, details) =>
      finishRender(undefined, `Render process stopped: ${details.reason}`));
    void worker.loadURL(entry + "?render").catch(error => finishRender(undefined, error.message));
    return;
  }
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
