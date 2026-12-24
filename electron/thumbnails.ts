import { nativeImage } from "electron";
import type { BackendProcess } from "./backend-process.js";

const THUMB_SIZE = 256;

export type ThumbnailResult = {
  path: string;
  dataUrl: string | null;
  source: "embedded" | "os" | "generated" | "missing";
  error: string | null;
};

function electronThumbnailsAvailable(): boolean {
  return typeof nativeImage.createThumbnailFromPath === "function";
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
    return {
      path: filePath,
      dataUrl: image.toDataURL(),
      source: "os",
      error: null,
    };
  } catch {
    return null;
  }
}

export async function loadThumbnail(
  backend: BackendProcess,
  filePath: string,
): Promise<ThumbnailResult> {
  const embedded = (await backend.invoke("try_embedded_thumbnail", {
    path: filePath,
  })) as ThumbnailResult | null;
  if (embedded?.dataUrl) {
    return embedded;
  }

  const osThumb = await electronOsThumbnail(filePath);
  if (osThumb) {
    return osThumb;
  }

  return (await backend.invoke("load_thumbnail", { path: filePath })) as ThumbnailResult;
}
