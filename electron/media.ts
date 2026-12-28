import formats from "./image-formats.json" with { type: "json" };
import { protocol } from "electron";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { viewerReads } from "./viewer-reads.js";

const NON_UTF8_PREFIX = "amba-bytes:";
const allowedMedia = new Map<string, "preview" | "thumbnail">();

export function registerMediaScheme(): void {
  protocol.registerSchemesAsPrivileged([
    {
      scheme: "amba-media",
      privileges: {
        standard: true,
        secure: true,
        supportFetchAPI: true,
        corsEnabled: true,
        stream: true,
      },
    },
  ]);
}

function mediaKey(filePath: string): string {
  return filePath.startsWith(NON_UTF8_PREFIX) ? filePath : path.resolve(filePath);
}

function fsPathFromUi(filePath: string): string | Buffer {
  if (!filePath.startsWith(NON_UTF8_PREFIX)) {
    return filePath;
  }
  return Buffer.from(filePath.slice(NON_UTF8_PREFIX.length), "hex");
}

export function allowMediaPath(filePath: string, kind: "preview" | "thumbnail" = "thumbnail"): string {
  const key = mediaKey(filePath);
  allowedMedia.delete(key);
  allowedMedia.set(key, kind);
  if (allowedMedia.size > 4096) allowedMedia.delete(allowedMedia.keys().next().value!);
  return `amba-media://local/${encodeURIComponent(key)}`;
}

export function mediaPathFromUrl(rawUrl: string): string | null {
  try {
    const parsed = new URL(rawUrl);
    if (parsed.protocol !== "amba-media:" || parsed.hostname !== "local") {
      return null;
    }
    const encoded = parsed.pathname.replace(/^\//, "");
    if (!encoded) {
      return null;
    }
    return decodeURIComponent(encoded);
  } catch {
    return null;
  }
}

export function handleMediaProtocol(): void {
  protocol.handle("amba-media", async (request) => {
    const filePath = mediaPathFromUrl(request.url);
    if (!filePath || !allowedMedia.has(filePath)) {
      return new Response("Not found", { status: 404 });
    }
    try {
      // readFile closes the handle before resolving. Chromium only receives bytes,
      // so keeping a texture on screen cannot keep a local or SMB file open.
      const nativePath = fsPathFromUi(filePath);
      const read = () => readFile(nativePath, { signal: request.signal });
      const bytes = process.platform === "win32" && allowedMedia.get(filePath) === "preview"
        ? await viewerReads.read(read)
        : await read();
      const ext = path.extname(nativePath.toString()).slice(1).toLowerCase();
      const type = Object.hasOwn(formats, ext) ? formats[ext as keyof typeof formats] : "image/jpeg";
      return new Response(bytes, { headers: {
        "Content-Type": type,
        "X-Content-Type-Options": "nosniff",
        "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox",
      } });
    } catch {
      return new Response("Not found", { status: 404 });
    }
  });
}
