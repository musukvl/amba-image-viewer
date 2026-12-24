import type {
  ConflictChoice,
  FileMetadata,
  FileOpResult,
  FolderEntry,
  GeoPoint,
  Histogram,
  ThumbnailResult,
} from "./types";

export type AppInfo = {
  name: string;
  version: string;
  identifier: string;
};

export type PaneSizes = {
  fileTreeWidth: number;
  infoPanelWidth: number;
};

export type StartupState = {
  currentFolder: string;
  homeFolder: string;
  lastFolderMissing: boolean;
  paneSizes: PaneSizes;
};

export type OpenFolderResult = {
  path: string;
  entries: FolderEntry[];
  shots: FolderEntry[];
  itemCount: number;
  jpegCount: number;
  shotCount: number;
};

export const DEFAULT_PANE_SIZES: PaneSizes = {
  fileTreeWidth: 240,
  infoPanelWidth: 300,
};

function bridge() {
  if (!window.amba) {
    throw new Error("Desktop backend unavailable");
  }
  return window.amba;
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return (await bridge().invoke(cmd, args)) as T;
}

export function desktopAvailable(): boolean {
  return Boolean(window.amba);
}

export async function loadAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("app_info");
}

export async function loadStartupState(): Promise<StartupState> {
  return invoke<StartupState>("load_startup_state");
}

export async function saveShellState(
  lastFolder: string | null,
  paneSizes: PaneSizes,
): Promise<void> {
  await invoke("save_shell_state", { lastFolder, paneSizes });
}

export async function openFolder(
  path: string,
  showHidden: boolean,
): Promise<OpenFolderResult> {
  return invoke<OpenFolderResult>("open_folder", { path, showHidden });
}

export async function listDir(path: string, showHidden: boolean): Promise<FolderEntry[]> {
  return invoke<FolderEntry[]>("list_dir", { path, showHidden });
}

export async function parentFolder(path: string): Promise<string> {
  return invoke<string>("parent_folder", { path });
}

export async function listRoots(): Promise<string[]> {
  return invoke<string[]>("list_roots");
}

export async function listNetwork(): Promise<string[]> {
  return invoke<string[]>("list_network");
}

export async function readMetadata(path: string): Promise<FileMetadata> {
  return invoke<FileMetadata>("read_metadata", { path });
}

export async function folderGeoPoints(
  path: string,
  showHidden: boolean,
): Promise<GeoPoint[]> {
  return invoke<GeoPoint[]>("folder_geo_points", { path, showHidden });
}

export async function loadThumbnail(path: string): Promise<ThumbnailResult> {
  return invoke<ThumbnailResult>("load_thumbnail", { path });
}

export async function readImageUrl(path: string): Promise<string> {
  return invoke<string>("read_image_url", { path });
}

export async function imageHistogram(path: string): Promise<Histogram> {
  return invoke<Histogram>("image_histogram", { path });
}

export async function renamePath(path: string, newName: string): Promise<FileOpResult> {
  return invoke<FileOpResult>("rename_path", { path, newName });
}

export async function copyPaths(
  sources: string[],
  destDir: string,
  conflict: ConflictChoice,
): Promise<FileOpResult> {
  return invoke<FileOpResult>("copy_paths", { sources, destDir, conflict });
}

export async function movePaths(
  sources: string[],
  destDir: string,
  conflict: ConflictChoice,
): Promise<FileOpResult> {
  return invoke<FileOpResult>("move_paths", { sources, destDir, conflict });
}

export async function createFolder(parent: string, name: string): Promise<FileOpResult> {
  return invoke<FileOpResult>("create_folder", { parent, name });
}

export async function trashPaths(paths: string[]): Promise<FileOpResult> {
  return invoke<FileOpResult>("trash_paths", { paths });
}

export async function watchFolder(path: string): Promise<void> {
  await invoke("watch_folder", { path });
}

export async function previewConflicts(
  sources: string[],
  destDir: string,
): Promise<string[]> {
  return invoke<string[]>("preview_conflicts", { sources, destDir });
}

export async function pathExists(path: string): Promise<boolean> {
  return invoke<boolean>("path_exists", { path });
}

export async function openPositionEditor(
  paths: string[],
  folder: string | null,
  lastKnown: { latitude: number; longitude: number } | null,
): Promise<void> {
  await invoke("open_position_editor", {
    paths,
    folder,
    lastLatitude: lastKnown?.latitude ?? null,
    lastLongitude: lastKnown?.longitude ?? null,
  });
}

export type PositionSaved = {
  message: string;
  paths: string[];
  latitude: number | null;
  longitude: number | null;
};

export async function onPositionSaved(
  handler: (saved: PositionSaved) => void,
): Promise<() => void> {
  return bridge().on("position-saved", (payload) => {
    if (payload && typeof payload === "object") {
      const saved = payload as Partial<PositionSaved>;
      handler({
        message: String(saved.message ?? ""),
        paths: Array.isArray(saved.paths) ? saved.paths.map(String) : [],
        latitude: typeof saved.latitude === "number" ? saved.latitude : null,
        longitude: typeof saved.longitude === "number" ? saved.longitude : null,
      });
      return;
    }
    handler({
      message: String(payload ?? ""),
      paths: [],
      latitude: null,
      longitude: null,
    });
  });
}

export async function onFolderChanged(
  handler: (path: string) => void,
): Promise<() => void> {
  return bridge().on("folder-changed", (payload) => handler(String(payload ?? "")));
}

export async function onFolderWatchError(
  handler: (message: string) => void,
): Promise<() => void> {
  return bridge().on("folder-watch-error", (payload) => handler(String(payload ?? "")));
}

export function errorMessage(err: unknown): string {
  if (typeof err === "string" && err.trim()) {
    return err;
  }
  if (err instanceof Error && err.message) {
    return err.message;
  }
  return "Unexpected error";
}
