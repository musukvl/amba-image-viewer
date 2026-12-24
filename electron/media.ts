import { protocol, net } from "electron";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const NON_UTF8_PREFIX = "amba-bytes:";
const allowedMedia = new Set<string>();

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

function fileUrlFromUi(filePath: string): string {
  const fsPath = fsPathFromUi(filePath);
  if (typeof fsPath === "string") {
    return pathToFileURL(fsPath).toString();
  }
  let encoded = "";
  for (const byte of fsPath) {
    if (byte === 0x2f) {
      encoded += "/";
    } else if (
      (byte >= 0x30 && byte <= 0x39) ||
      (byte >= 0x41 && byte <= 0x5a) ||
      (byte >= 0x61 && byte <= 0x7a) ||
      byte === 0x2d ||
      byte === 0x2e ||
      byte === 0x5f ||
      byte === 0x7e
    ) {
      encoded += String.fromCharCode(byte);
    } else {
      encoded += `%${byte.toString(16).toUpperCase().padStart(2, "0")}`;
    }
  }
  return `file://${encoded}`;
}

export function allowMediaPath(filePath: string): string {
  const key = mediaKey(filePath);
  allowedMedia.add(key);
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
  protocol.handle("amba-media", (request) => {
    const filePath = mediaPathFromUrl(request.url);
    if (!filePath || !allowedMedia.has(filePath)) {
      return new Response("Not found", { status: 404 });
    }
    const fsPath = fsPathFromUi(filePath);
    if (!fs.existsSync(fsPath)) {
      return new Response("Not found", { status: 404 });
    }
    return net.fetch(fileUrlFromUi(filePath));
  });
}
