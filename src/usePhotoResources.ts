import { useEffect, useState } from "react";
import { errorMessage, imageHistogram, readImageUrl, readMetadata, readTextPreview } from "./backend";
import type { SelectionTargets } from "./selectionTargets";
import { metadataRevision, previewRevision, type FolderIndex } from "./session";
import {
  folderName,
  loadingImageStatus,
  loadingHistogramStatus,
  readingMetadataStatus,
} from "./status";

type Result<T> = { key: string; data: T | null; error: string | null };
type Operation = (id: string, message: string | null) => void;

// A stale result must be invisible even on the render before effect cleanup runs.
function useResource<T>(
  id: string,
  path: string,
  revision: string,
  message: string,
  read: (path: string, revision: string) => Promise<T>,
  setOperation: Operation,
) {
  const key = JSON.stringify([path, revision]);
  const [result, setResult] = useState<Result<T> | null>(null);
  useEffect(() => {
    if (!path) {
      setResult(null);
      return;
    }
    let active = true;
    setOperation(id, message);
    void read(path, revision)
      .then(
        (data) => {
          if (active) setResult({ key, data, error: null });
        },
        (err) => {
          if (active) setResult({ key, data: null, error: errorMessage(err) });
        },
      )
      .finally(() => {
        if (active) setOperation(id, null);
      });
    return () => {
      active = false;
      setOperation(id, null);
    };
  }, [key, id, path, revision, message, read, setOperation]);
  const current = path && result?.key === key ? result : null;
  return {
    data: current?.data ?? null,
    error: current?.error ?? null,
    loading: Boolean(path && !current),
  };
}

export function usePhotoResources(
  folder: string,
  revision: number,
  index: FolderIndex,
  targets: SelectionTargets,
  viewer: boolean,
  setOperation: Operation,
) {
  const { card, preview, textFile, inspector: file, selected } = targets;
  const pixelKey = card ? previewRevision(card, index) : "";
  const metadataPath = selected.length > 1 ? "" : (file?.path ?? folder);
  const details = useResource(
    "metadata",
    metadataPath,
    file ? metadataRevision(file, index) : String(revision),
    readingMetadataStatus(file?.name ?? folderName(folder)),
    readMetadata,
    setOperation,
  );
  const histogram = useResource(
    "histogram",
    card?.isJpeg && preview ? preview.path : "",
    pixelKey,
    loadingHistogramStatus(preview?.name ?? ""),
    imageHistogram,
    setOperation,
  );
  const image = useResource(
    "image",
    viewer && preview && !textFile ? preview.path : "",
    pixelKey,
    loadingImageStatus(preview?.name ?? ""),
    readImageUrl,
    setOperation,
  );
  const text = useResource(
    "text",
    textFile?.path ?? "",
    textFile ? JSON.stringify([textFile.modifiedMs, textFile.size, index.location?.revision]) : "",
    "Loading text…",
    readTextPreview,
    setOperation,
  );
  return { details, histogram, image, text };
}
