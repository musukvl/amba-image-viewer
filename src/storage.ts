import { locationKey, parentPath } from "./format";
import type { Capabilities, LocationInfo } from "./types";
import type { FolderIndex } from "./session";

const blocked: Capabilities = {
  rename: false, remove: false, transfer: false, create: false, position: false, openWith: false,
};
const ordinary: Capabilities = {
  rename: true, remove: true, transfer: true, create: true, position: true, openWith: true,
};

export function oneDriveRoot(path: string) {
  return path.match(/^(?:onedrive:\/\/[^/]+|\/.*?\/gvfs\/onedrive:[^/]+)/i)?.[0];
}

export function devicePath(path: string) {
  return path.startsWith("device://") || /\/gvfs\/(mtp|gphoto2):/.test(path);
}

export function canOpenInFileManager(path: string) {
  // Virtual device addresses and SMB server listings have no native directory.
  return !!path && !path.startsWith("device://") && !path.startsWith("amba-bytes:") &&
    !/^smb:\/\/[^/]+$/i.test(locationKey(path));
}

// Paths from clipboard and unopened tree branches may not have a listing yet.
// Backend authorization always resolves the native target again before writes.
export function actionsFor(path: string, location?: LocationInfo, index?: FolderIndex,
  roots?: ReadonlySet<string>): Capabilities {
  if (!path) return blocked;
  const key = locationKey(path);
  if (location && key === locationKey(location.identity)) return location.capabilities;
  const explicit = index?.files.get(path)?.capabilities;
  if (explicit) return explicit;
  const cloud = oneDriveRoot(path);
  if (cloud) return { ...blocked, transfer: key !== locationKey(cloud) };
  if (devicePath(path) || /^smb:\/\/[^/]+$/i.test(key)) return blocked;
  if (roots?.has(key) || /^smb:\/\/[^/]+\/[^/]+$/i.test(key) || locationKey(parentPath(path)) === key) {
    return { ...blocked, create: true };
  }
  if (location && locationKey(parentPath(path)) === locationKey(location.identity)) {
    return location.children;
  }
  return ordinary;
}
