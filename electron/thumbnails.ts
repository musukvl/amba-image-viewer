import { app, nativeImage } from "electron";
import { createHash, randomUUID } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import type { BackendProcess } from "./backend-process.js";
import { allowMediaPath } from "./media.js";

const THUMB_SIZE = 256;

export type ThumbnailResult = {
  path: string;
  url: string | null;
  source: "embedded" | "os" | "generated" | "original" | "missing";
  error: string | null;
};

type BackendThumbnail = {
  path: string;
  filePath: string | null;
  mime: string | null;
  source: ThumbnailResult["source"];
  error: string | null;
};

export function electronThumbnailsAvailable(): boolean {
  // Windows shell extensions control their own file handles. Use the same
  // short-lived Rust reader as the viewer for embedded and generated previews.
  return process.platform !== "win32" && typeof nativeImage.createThumbnailFromPath === "function";
}

function electronThumbCachePath(filePath: string): string {
  const digest = createHash("sha256").update(filePath).digest("hex");
  return path.join(app.getPath("temp"), "amba-electron-thumbs", `${digest}.png`);
}

async function electronOsThumbnail(filePath: string): Promise<ThumbnailResult | null> {
  if (!electronThumbnailsAvailable()) {
    return null;
  }
  try {
    const image = await nativeImage.createThumbnailFromPath(filePath, {
      width: THUMB_SIZE,
      height: THUMB_SIZE,
    });
    if (!image || image.isEmpty()) {
      return null;
    }
    const cachePath = electronThumbCachePath(filePath);
    fs.mkdirSync(path.dirname(cachePath), { recursive: true });
    const staged = cachePath + "." + randomUUID();
    try {
      fs.writeFileSync(staged, image.toPNG());
      fs.renameSync(staged, cachePath);
    } finally { fs.rmSync(staged, { force: true }); }
    return {
      path: filePath,
      url: allowMediaPath(cachePath),
      source: "os",
      error: null,
    };
  } catch {
    return null;
  }
}

function toRendererThumbnail(thumb: BackendThumbnail): ThumbnailResult {
  return {
    path: thumb.path,
    url: thumb.filePath
      ? allowMediaPath(thumb.filePath, thumb.source === "original" ? "preview" : "thumbnail")
      : null,
    source: thumb.source,
    error: thumb.error,
  };
}

async function localFilesystemPath(
  backend: BackendProcess,
  filePath: string,
): Promise<string> {
  if (!/^(smb:|\\\\)/i.test(filePath) && !filePath.startsWith("//")) {
    return filePath;
  }
  try {
    return String(await backend.invoke("local_path", { path: filePath }));
  } catch {
    return filePath;
  }
}

export async function loadThumbnail(
  backend: BackendProcess,
  filePath: string,
): Promise<ThumbnailResult> {
  if (!electronThumbnailsAvailable() || /\/gvfs\/onedrive:/.test(filePath) || /^(onedrive:\/\/|device:\/\/|amba-bytes:)|\.arw$/i.test(filePath)) {
    return toRendererThumbnail(
      (await backend.invoke("load_thumbnail", { path: filePath })) as BackendThumbnail,
    );
  }
  const embedded = (await backend.invoke("try_embedded_thumbnail", {
    path: filePath,
  })) as BackendThumbnail | null;
  if (embedded?.filePath) {
    return toRendererThumbnail(embedded);
  }

  const osThumb = await electronOsThumbnail(await localFilesystemPath(backend, filePath));
  if (osThumb) {
    return {
      ...osThumb,
      path: filePath,
    };
  }

  return toRendererThumbnail(
    (await backend.invoke("load_thumbnail", { path: filePath })) as BackendThumbnail,
  );
}
