import { invoke, isTauri } from "@tauri-apps/api/core";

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

export type FolderEntry = {
  name: string;
  path: string;
  isDir: boolean;
  isJpeg: boolean;
};

export type OpenFolderResult = {
  path: string;
  entries: FolderEntry[];
  itemCount: number;
  jpegCount: number;
};

export const DEFAULT_PANE_SIZES: PaneSizes = {
  fileTreeWidth: 240,
  infoPanelWidth: 300,
};

export function desktopAvailable(): boolean {
  return isTauri();
}

export async function loadAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("app_info");
}

export async function pingBackend(): Promise<string> {
  return invoke<string>("ping");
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

export async function openFolder(path: string): Promise<OpenFolderResult> {
  return invoke<OpenFolderResult>("open_folder", { path });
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
