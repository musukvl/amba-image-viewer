import { formatBytes, formatPath, formatTime } from "../format";
import type { FileMetadata } from "../types";

type FileInfoProps = {
  metadata: FileMetadata | null;
  fallbackName: string;
  fallbackPath: string;
};

function fileType(metadata: FileMetadata | null, path: string): string {
  if (metadata?.isDir) {
    return "Folder";
  }
  if (metadata?.isJpeg) {
    return "JPEG image";
  }
  const name = (metadata?.name ?? path).toLowerCase();
  if (name.endsWith(".xmp")) {
    return "XMP sidecar";
  }
  if (name.endsWith(".arw")) {
    return "ARW image";
  }
  return "File";
}

export function FileInfo({ metadata, fallbackName, fallbackPath }: FileInfoProps) {
  const created = metadata ? formatTime(metadata.createdMs) : "";
  return (
    <div className="placeholder-card">
      <h2>{metadata?.name ?? fallbackName}</h2>
      <p>{formatPath(metadata?.path ?? fallbackPath)}</p>
      <p>Size: {metadata ? formatBytes(metadata.size) : "…"}</p>
      {created ? <p>Created: {created}</p> : null}
      <p>Modified: {metadata ? formatTime(metadata.modifiedMs) || "Unavailable" : "…"}</p>
      <p>Type: {fileType(metadata, fallbackPath)}</p>
      <p className="placeholder">This file is not previewed in v1.</p>
    </div>
  );
}
