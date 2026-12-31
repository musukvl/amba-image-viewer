import { expect, it } from "vitest";
import { EventEmitter } from "node:events";
import { acceptsCommand, externalMapLink, LiveWindow, viewerEntry } from "../electron/window-policy";

it("always uses the bundled page in production and only local HTTP in development", () => {
  const local = "file:///app/index.html";
  expect(viewerEntry(true, local, "https://example.invalid/")).toBe(local);
  expect(viewerEntry(false, local, "http://127.0.0.1:1420")).toBe("http://127.0.0.1:1420/");
  expect(() => viewerEntry(false, local, "https://example.invalid/")).toThrow();
});

it("keeps viewer and editor commands bound to the application document", () => {
  const entry = "file:///app/index.html";
  expect(acceptsCommand("viewer", entry, entry, "open_folder")).toBe(true);
  for (const command of ["read_text_preview", "read_crop", "save_crop", "set_jpeg_rating", "prepare_render", "render_jpg", "available_ai_apps"]) {
    expect(acceptsCommand("viewer", entry, entry, command)).toBe(true);
    expect(acceptsCommand("editor", entry, entry, command)).toBe(false);
  }
  expect(acceptsCommand("viewer", entry, entry, "render_done")).toBe(false);
  expect(acceptsCommand("render", entry + "?render", entry, "render_done")).toBe(true);
  expect(acceptsCommand("render", entry + "?render", entry, "save_crop")).toBe(false);
  expect(acceptsCommand("render", entry + "?render", entry, "delete_paths")).toBe(false);
  expect(acceptsCommand("viewer", entry, entry, "open_in_file_manager")).toBe(true);
  expect(acceptsCommand("editor", entry, entry, "open_in_file_manager")).toBe(false);
  expect(acceptsCommand("viewer", entry, entry, "open_ai_chat")).toBe(true);
  expect(acceptsCommand("editor", entry, entry, "open_ai_chat")).toBe(false);
  expect(acceptsCommand("viewer", entry, entry, "ai_paths")).toBe(false);
  for (const command of ["prepare_file_drag", "start_file_drag"]) {
    expect(acceptsCommand("viewer", entry, entry, command)).toBe(true);
    expect(acceptsCommand("editor", entry, entry, command)).toBe(false);
    expect(acceptsCommand("render", entry, entry, command)).toBe(false);
  }
  expect(acceptsCommand("editor", entry + "?editor=position", entry, "preview_positions")).toBe(true);
  expect(acceptsCommand("editor", entry, entry, "delete_paths")).toBe(false);
  expect(acceptsCommand("viewer", entry, entry, "set_photo_positions")).toBe(false);
  for (const url of ["https://example.invalid/", "file:///other/index.html", "about:blank"]) {
    expect(acceptsCommand("viewer", url, entry, "open_folder")).toBe(false);
  }
  expect(acceptsCommand("viewer", entry, entry, "unknown")).toBe(false);
});

it("limits external navigation to attribution and map coordinates", () => {
  const maps = "https://www.google.com/maps/search/?api=1&query=";
  expect(externalMapLink(maps + "55.1%2C-31")).toBe(true);
  expect(externalMapLink("https://www.openstreetmap.org/copyright")).toBe(true);
  for (const url of [maps + "99,2", maps + "text", maps + "1,2&other=3", "https://example.invalid/", "file:///"]) {
    expect(externalMapLink(url)).toBe(false);
  }
});

it("keeps the replacement registered when a destroyed viewer closes late", () => {
  class Window extends EventEmitter {
    destroyed = false;
    isDestroyed() { return this.destroyed; }
  }
  const viewer = new LiveWindow<Window>();
  const first = new Window(), replacement = new Window();
  viewer.register(first);
  first.destroyed = true;
  expect(viewer.current).toBeNull();
  viewer.register(replacement);
  first.emit("closed");
  expect(viewer.current).toBe(replacement);
  replacement.emit("closed");
  expect(viewer.current).toBeNull();
});
