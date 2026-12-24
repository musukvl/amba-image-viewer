import { protocol, net } from "electron";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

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

export function allowMediaPath(filePath: string): string {
  const resolved = path.resolve(filePath);
  allowedMedia.add(resolved);
  return `amba-media://local/${encodeURIComponent(resolved)}`;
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
    return path.resolve(decodeURIComponent(encoded));
  } catch {
    return null;
  }
}

export function handleMediaProtocol(): void {
  protocol.handle("amba-media", (request) => {
    const filePath = mediaPathFromUrl(request.url);
    if (!filePath || !allowedMedia.has(filePath) || !fs.existsSync(filePath)) {
      return new Response("Not found", { status: 404 });
    }
    return net.fetch(pathToFileURL(filePath).toString());
  });
}
