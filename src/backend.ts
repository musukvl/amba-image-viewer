import type { TransferChildren } from "./transferController";
import { renderCrop, type CropState, type Recipe } from "./crop";
import type {
  ConflictChoice,
  FileMetadata,
  FileOpResult,
  FolderEntry, LocationInfo,
  GeoPoint,
  Histogram,
  MetadataGroup,
  RenameTarget, ReviewedFile, PositionResult, TransferReview,
  StorageLocation,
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

type ShellSettings = {
  lastFolder: string | null;
  launchPath?: string;
  paneSizes: PaneSizes;
};

export type StartupState = {
  currentFolder: string;
  homeFolder: string;
  lastFolderMissing: boolean;
  selectedPath?: string | null;
  showHidden?: boolean;
  launchError?: string | null;
};

export type OpenFolderResult = {
  location?: LocationInfo;
  geo?: { points: GeoPoint[]; needsScan: boolean };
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

async function invoke<T>(cmd: import("../electron/window-policy").DesktopCommand, args?: Record<string, unknown>): Promise<T> {
  return (await bridge().invoke(cmd, args)) as T;
}

export function desktopAvailable(): boolean {
  return Boolean(window.amba);
}

export async function loadAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("app_info");
}

export function loadShellSettings(): Promise<ShellSettings> {
  return invoke<ShellSettings>("load_shell_settings");
}

export function resolveStartupFolder({ lastFolder, launchPath }: Pick<ShellSettings, "lastFolder" | "launchPath">): Promise<StartupState> {
  return invoke<StartupState>("resolve_startup_folder", { lastFolder, launchPath });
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
  navigation = false,
): Promise<OpenFolderResult> {
  return invoke<OpenFolderResult>("open_folder", { path, showHidden, navigation });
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

export async function listStorage(): Promise<StorageLocation[]> {
  return invoke<StorageLocation[]>("list_storage");
}

export async function listNetwork(mappedOnly = false): Promise<string[]> {
  return invoke<string[]>("list_network", { mappedOnly });
}

export async function readMetadata(path: string): Promise<FileMetadata> {
  return invoke<FileMetadata>("read_metadata", { path });
}

export function setJpegRating(path: string, rating: number) {
  return invoke<void>("set_jpeg_rating", { path, rating });
}

export function readMetadataFields(path: string) {
  return invoke<MetadataGroup[]>("read_metadata_fields", { path });
}

export async function folderGeoPoints(path: string, showHidden: boolean): Promise<GeoPoint[]> {
  return invoke<GeoPoint[]>("folder_geo_points", { path, showHidden });
}

export function photoGeoPoint(path: string, showHidden: boolean) {
  return invoke<GeoPoint | null>("photo_geo_point", { path, showHidden });
}

export async function loadThumbnail(
  path: string,
  revision?: string,
  size?: number,
): Promise<ThumbnailResult> {
  return invoke<ThumbnailResult>("load_thumbnail", { path, revision, size });
}

export async function readImageUrl(path: string, revision: string): Promise<string> {
  return invoke<string>("read_image_url", { path, revision });
}

export function openDefault(path: string): Promise<void> {
  return invoke("open_default", { path });
}

export function openInFileManager(path: string, isDir: boolean): Promise<void> {
  return invoke("open_in_file_manager", { path, isDir });
}

export function openWith(path: string): Promise<void> {
  return invoke("open_with", { path });
}

export type AiApp = "vscode" | "codex";
export type AiChatTarget = { folder: string | null; files: string[] };

export function availableAiApps() {
  return invoke<Record<AiApp, boolean>>("available_ai_apps");
}

export function openAiChat(app: AiApp, target: AiChatTarget): Promise<void> {
  return invoke("open_ai_chat", { app, ...target });
}

export async function imageHistogram(path: string): Promise<Histogram> {
  return invoke<Histogram>("image_histogram", { path });
}

export async function renamePath({ path, kind }: RenameTarget, newName: string) {
  return invoke<[string, string][]>("rename_path", { path, kind, newName });
}

export function writeClipboardFiles(paths: string[], children: TransferChildren): Promise<void> {
  return invoke("write_clipboard_files", { paths, children });
}

export const systemCut = {
  write: (paths: string[], children: TransferChildren) => navigator.platform.startsWith("Linux")
    ? invoke<number>("cut_clipboard_files", { paths, children })
    : invoke<number>("write_clipboard_files", { paths, children, cut: true }),
  check: (sequence: number, clear: boolean) => invoke<boolean>("check_clipboard_cut", { sequence, clear }),
};

export function readClipboardFiles(): Promise<{ sources: string[]; cutSequence: number | null }> {
  return invoke("read_clipboard_files", { withOperation: true });
}

export function planTransfer(sources: string[], destDir: string, children?: TransferChildren) {
  return invoke<TransferReview[]>("plan_transfer", { sources, destDir, children });
}

export function executeTransfer(
  mode: "copy" | "cut", sources: string[], destDir: string,
  plan: TransferReview[], choices: ConflictChoice[], children?: TransferChildren,
) {
  return invoke<FileOpResult | { reviewChanged: true }>(mode === "copy" ? "copy_paths" : "move_paths", {
    sources, destDir, plan, choices, children,
  });
}

export async function createFolder(parent: string, name: string): Promise<FileOpResult> {
  return invoke<FileOpResult>("create_folder", { parent, name });
}

export type DeleteTarget = ReviewedFile & { isDir: boolean };

export async function previewDelete(paths: string[]): Promise<DeleteTarget[]> {
  return invoke<DeleteTarget[]>("preview_delete", { paths });
}

export async function deletePaths(paths: string[], confirmed: DeleteTarget[]): Promise<FileOpResult> {
  return invoke<FileOpResult>("delete_paths", { paths, confirmed });
}

export async function watchFolder(path: string): Promise<void> {
  await invoke("watch_folder", { path });
}

export async function pathExists(path: string): Promise<boolean> {
  return invoke<boolean>("path_exists", { path });
}

// Use the main map's in-memory snapshot, including an empty result. If
// its first scan is still running the editor gets the points when it finishes.
export function observeNearbyPositions(folder: string, showHidden: boolean, update: (points: GeoPoint[], refreshed: boolean) => void) {
  let awaitingSnapshot = true;
  const stop = bridge().on("nearby-positions", payload => {
    const data = payload as { folder: string; showHidden: boolean; points: GeoPoint[] };
    if (data.folder === folder && data.showHidden === showHidden) {
      awaitingSnapshot = false;
      update(data.points, true);
    }
  });
  void invoke<GeoPoint[]>("position_editor_points", { folder, showHidden }).then(points => {
    if (awaitingSnapshot) update(points, false);
  }, () => { /* An empty map remains usable. */ });
  return () => {
    awaitingSnapshot = false;
    stop();
  };
}

export function rememberPositionPick(folder: string, showHidden: boolean, latitude: number, longitude: number) {
  return invoke<void>("position_editor_pick", { folder, showHidden, latitude, longitude });
}

export async function openPositionEditor(
  paths: string[],
  folder: string,
  showHidden: boolean,
  photo: GeoPoint | null,
): Promise<void> {
  await invoke("open_position_editor", {
    paths,
    folder,
    showHidden,
    photo,
  });
}

export type PositionSaved = {
  folder: string;
  message: string;
  paths: string[];
  latitude: number | null;
  longitude: number | null;
};

export function previewPositions(paths: string[]) {
  return invoke<ReviewedFile[]>("preview_positions", { paths });
}

export function savePhotoPositions(paths: string[], latitude: number, longitude: number,
  reviewed: ReviewedFile[], retry?: string[]) {
  return invoke<PositionResult>("set_photo_positions", { paths, latitude, longitude, reviewed, retry });
}

export function reportPositionProgress(saved: PositionSaved) {
  return invoke<void>("position_editor_progress", { ...saved, saved: true });
}

export function finishPositionEditor(saved?: PositionSaved) {
  return invoke<void>(
    "position_editor_done",
    saved ? { saved: true, ...saved } : { saved: false },
  );
}

export function onPositionSaved(handler: (saved: PositionSaved) => void): () => void {
  return bridge().on("position-saved", (payload) => {
    if (payload && typeof payload === "object") {
      const saved = payload as Partial<PositionSaved>;
      handler({
        folder: String(saved.folder ?? ""),
        message: String(saved.message ?? ""),
        paths: Array.isArray(saved.paths) ? saved.paths.map(String) : [],
        latitude: typeof saved.latitude === "number" ? saved.latitude : null,
        longitude: typeof saved.longitude === "number" ? saved.longitude : null,
      });
      return;
    }
    handler({
      folder: "",
      message: String(payload ?? ""),
      paths: [],
      latitude: null,
      longitude: null,
    });
  });
}

export function onFolderChanged(handler: (path: string) => void): () => void {
  return bridge().on("folder-changed", (payload) => handler(String(payload ?? "")));
}

export function onFolderWatchError(
  handler: (folder: string, message: string) => void,
): () => void {
  return bridge().on("folder-watch-error", (payload) => {
    const error = payload as { folder?: string; message?: string } | null;
    if (error?.folder) handler(error.folder, error.message ?? "Could not watch folder");
  });
}

export function errorMessage(err: unknown): string {
  if (typeof err === "string" && err.trim()) {
    return err;
  }
  if (err instanceof Error && err.message) {
    return err.message.replace(/^Error invoking remote method 'amba:invoke': (?:Error: )?/, "");
  }
  return "Unexpected error";
}

export function readTextPreview(path: string) {
  return invoke<{ text: string; truncated: boolean }>("read_text_preview", { path });
}

export function readCrop(path: string) {
  return invoke<CropState>("read_crop", { path });
}

type ExportResult = { exported: string; exportedPath: string };

export function saveCrop(path: string, revision: string, profile: string, recipe: Recipe, jpeg: ArrayBuffer) {
  return invoke<ExportResult | null>("save_crop", { path, revision, profile, recipe, jpeg });
}

export async function renderJpg(path?: string) {
  const { sourcePath, revision, recipe } = await invoke<{
    sourcePath: string; revision: string; recipe: Recipe;
  }>("prepare_render", { path });
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = await readImageUrl(sourcePath, revision);
  await image.decode();
  if (image.naturalWidth !== recipe.size[0] || image.naturalHeight !== recipe.size[1]) {
    throw new Error("Image dimensions changed. Open Edit and choose a new crop.");
  }
  const jpeg = await renderCrop(image, recipe);
  return invoke<ExportResult | null>("render_jpg", { path, revision, jpeg });
}
