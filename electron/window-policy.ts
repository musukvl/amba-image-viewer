const viewer = [
  "load_shell_settings", "save_shell_state", "app_info", "resolve_startup_folder",
  "list_roots", "list_network", "list_storage", "list_dir", "open_folder", "parent_folder",
  "path_exists", "watch_folder", "load_thumbnail", "read_image_url", "read_text_preview", "read_crop", "save_crop", "image_histogram",
  "prepare_render", "render_jpg",
  "read_metadata", "set_jpeg_rating", "read_metadata_fields", "open_default", "open_with", "open_in_file_manager",
  "available_ai_apps", "open_ai_chat", "folder_geo_points",
  "photo_geo_point", "open_position_editor", "rename_path", "create_folder",
  "write_clipboard_files", "read_clipboard_files", "cut_clipboard_files", "check_clipboard_cut",
  "prepare_file_drag", "start_file_drag",
  "plan_transfer", "copy_paths",
  "move_paths", "preview_delete", "delete_paths", "gpu_status",
] as const;
const editor = [
  "position_editor_points", "position_editor_pick", "photo_geo_point", "preview_positions",
  "set_photo_positions", "position_editor_progress", "position_editor_done",
] as const;

const render = ["prepare_render", "read_image_url", "render_jpg", "render_done"] as const;
export const commands = { viewer, editor, render };
export type Role = keyof typeof commands;
export type DesktopCommand = typeof commands[Role][number];

export function viewerEntry(packaged: boolean, localFile: string, developmentUrl?: string) {
  if (packaged || !developmentUrl) return localFile;
  const url = new URL(developmentUrl);
  if (url.protocol !== "http:" || !["127.0.0.1", "localhost", "[::1]"].includes(url.hostname) ||
      url.username || url.password || url.search || url.hash) {
    throw new Error("The development server must use a local HTTP address");
  }
  return url.href;
}

export function acceptsCommand(role: Role, url: string, entry: string, command: string) {
  return url.split(/[?#]/, 1)[0] === entry && commands[role].some(name => name === command);
}

export function externalMapLink(raw: string): boolean {
  if (raw === "https://www.openstreetmap.org/copyright") return true;
  try {
    const url = new URL(raw);
    if (url.origin !== "https://www.google.com" || url.username || url.password || url.hash ||
        url.pathname !== "/maps/search/" || url.searchParams.size !== 2 ||
        url.searchParams.get("api") !== "1") return false;
    const coordinates = url.searchParams.get("query")?.split(",");
    return coordinates?.length === 2 && coordinates.every((s, i) =>
      s.trim() !== "" && Number.isFinite(Number(s)) && Math.abs(Number(s)) <= (i ? 180 : 90));
  } catch {
    return false;
  }
}

// A window can be destroyed before its close handler runs. A late event must
// never unregister a replacement created during activation.
export class LiveWindow<T extends { isDestroyed(): boolean; once(event: "closed", listener: () => void): unknown }> {
  private window: T | null = null;

  register(window: T) {
    this.window = window;
    window.once("closed", () => {
      if (this.window === window) this.window = null;
    });
  }

  get current() {
    return this.window?.isDestroyed() ? null : this.window;
  }
}
