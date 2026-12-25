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
  if (/^(smb|device):\/\//i.test(trimmed)) {
    const withoutSlash = trimmed.replace(/\/+$/, "");
    const rest = withoutSlash.slice(withoutSlash.indexOf("://") + 3);
    if (!rest.includes("/")) {
      return withoutSlash;
    }
    return withoutSlash.slice(0, withoutSlash.lastIndexOf("/"));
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
    if (folder === current) return true;
    const parent = parentPath(current);
    if (parent === current) break;
    current = parent;
  }
  return false;
}

export function rebasePath(path: string, from: string, to: string): string {
  if (path === from) return to;
  const bytes = decodeUiBytes(path);
  if (bytes) {
    const prefix = decodeUiBytes(from) ?? new TextEncoder().encode(from);
    if (bytes[prefix.length] !== 0x2f || !prefix.every((b, i) => bytes[i] === b)) return path;
    const dest = decodeUiBytes(to) ?? new TextEncoder().encode(to);
    return uiPathFromBytes(new Uint8Array([...dest, ...bytes.slice(prefix.length)]));
  }
  if (path.startsWith(from + "/") || path.startsWith(from + "\\")) {
    return to + path.slice(from.length);
  }
  return path;
}

export const AMBA_DRAG_TYPE = "application/x-amba-paths";
