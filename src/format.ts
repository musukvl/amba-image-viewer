export function formatBytes(size: number): string {
  if (size < 1024) {
    return `${size} B`;
  }
  if (size < 1024 * 1024) {
    return `${(size / 1024).toFixed(1)} KB`;
  }
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatTime(ms: number | null): string {
  if (ms == null) {
    return "";
  }
  return new Date(ms).toLocaleString();
}

// Remote URIs are encoded identifiers. Decode only the path components for display.
function readablePath(path: string, editable: boolean): string {
  if (!/^(?:smb|onedrive):\/\//i.test(path) || !path.includes("%")) return path;
  return path.split("/").map((part, index) => {
    if (index < 3 || !part.includes("%")) return part;
    try {
      const decoded = decodeURIComponent(part);
      // An escaped separator or control character must not change the visible path.
      if (/[\/\\\x00-\x1f\x7f]/.test(decoded)) return part;
      // Enter parses escapes again, so a literal "%20" must remain "%2520".
      return editable ? decoded.replace(/%(?=[\da-f]{2})/gi, "%25") : decoded;
    } catch {
      return part;
    }
  }).join("/");
}

export function formatPath(path: string): string {
  return readablePath(path, false);
}

export function formatAddress(path: string): string {
  if (!/^(?:smb|onedrive):\/\//i.test(path)) return path;
  return readablePath(path, true).replace(/\s+$/, encodeURIComponent);
}

const NON_UTF8_PREFIX = "amba-bytes:";

function decodeUiBytes(path: string): Uint8Array | null {
  if (!path.startsWith(NON_UTF8_PREFIX)) {
    return null;
  }
  const hex = path.slice(NON_UTF8_PREFIX.length);
  if (hex.length % 2 !== 0) {
    return null;
  }
  const bytes = new Uint8Array(hex.length / 2);
  for (let index = 0; index < bytes.length; index += 1) {
    const value = Number.parseInt(hex.slice(index * 2, index * 2 + 2), 16);
    if (Number.isNaN(value)) {
      return null;
    }
    bytes[index] = value;
  }
  return bytes;
}

function encodeUiBytes(bytes: Uint8Array): string {
  return `${NON_UTF8_PREFIX}${[...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("")}`;
}

function uiPathFromBytes(bytes: Uint8Array): string {
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return encodeUiBytes(bytes);
  }
}

// Fold only the provider authority. A mapped drive may contain case-sensitive names.
export function locationKey(path: string): string {
  if (/^[A-Za-z]:/.test(path)) {
    const tail = path.slice(2).replace(/\//g, "\\").replace(/\\+$/, "");
    return path[0].toUpperCase() + ":" + (tail || "\\");
  }
  return path.replace(/^smb:\/\/[^/]+/i, host => host.toLowerCase()).replace(/\/+$/, "") || path;
}

export function pathsEqual(a: string, b: string) {
  return locationKey(a) === locationKey(b);
}

export function parentPath(path: string): string {
  const encoded = decodeUiBytes(path);
  if (encoded) {
    let end = encoded.length;
    while (end > 1 && encoded[end - 1] === 0x2f) {
      end -= 1;
    }
    let index = end - 1;
    while (index >= 0 && encoded[index] !== 0x2f) {
      index -= 1;
    }
    if (index <= 0) {
      return uiPathFromBytes(encoded.slice(0, 1));
    }
    return uiPathFromBytes(encoded.slice(0, index));
  }
  const trimmed = path.trim();
  if (/^(smb|onedrive|device):\/\//i.test(trimmed)) {
    const withoutSlash = trimmed.replace(/\/+$/, "");
    const rest = withoutSlash.slice(withoutSlash.indexOf("://") + 3);
    if (!rest.includes("/")) {
      return withoutSlash;
    }
    return withoutSlash.slice(0, withoutSlash.lastIndexOf("/"));
  }
  if (path.startsWith("/")) {
    const clean = path.replace(/\/+$/, "");
    return clean.slice(0, Math.max(0, clean.lastIndexOf("/"))) || "/";
  }
  const normalized = path.replace(/[\\/]+$/, "");
  if (/^[A-Za-z]:$/.test(normalized)) {
    return `${normalized}\\`;
  }
  const index = Math.max(normalized.lastIndexOf("/"), normalized.lastIndexOf("\\"));
  if (index <= 0) {
    return normalized.startsWith("/") ? "/" : normalized;
  }
  if (index === 2 && /^[A-Za-z]:/.test(normalized)) {
    return `${normalized.slice(0, 2)}\\`;
  }
  return normalized.slice(0, index);
}

export function isFolderAncestor(folder: string, current: string): boolean {
  while (current) {
    if (pathsEqual(folder, current)) return true;
    const parent = parentPath(current);
    if (parent === current) break;
    current = parent;
  }
  return false;
}

export function rebasePath(path: string, from: string, to: string): string {
  if (pathsEqual(path, from)) return to;
  const bytes = decodeUiBytes(path);
  if (bytes) {
    const prefix = decodeUiBytes(from) ?? new TextEncoder().encode(from);
    if (bytes[prefix.length] !== 0x2f || !prefix.every((b, i) => bytes[i] === b)) return path;
    const dest = decodeUiBytes(to) ?? new TextEncoder().encode(to);
    return uiPathFromBytes(new Uint8Array([...dest, ...bytes.slice(prefix.length)]));
  }
  if (pathsEqual(path.slice(0, from.length), from) && ["/", "\\"].includes(path[from.length])) {
    return to + path.slice(from.length);
  }
  return path;
}

export const AMBA_DRAG_TYPE = "application/x-amba-paths";
