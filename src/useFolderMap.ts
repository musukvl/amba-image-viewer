import { gpsScanStatus } from "./status";
import { useCallback, useEffect, useState } from "react";
import { type OpenFolderResult, type PositionSaved, errorMessage, folderGeoPoints } from "./backend";
import { fileName } from "./transfer";
import type { GeoPoint } from "./types";

export type GpsScan = "pending" | "complete" | "failed" | "unavailable";

export function initialGpsScan(snapshot: OpenFolderResult): GpsScan {
  if (snapshot.location?.provider === "onedrive" && snapshot.geo?.needsScan !== false) return "unavailable";
  // Windows MTP exposes per-photo previews only. Mounted devices with a
  // native geo snapshot can still use the normal folder scan.
  if (snapshot.location?.provider === "portable" && !snapshot.geo) return "unavailable";
  return snapshot.geo?.needsScan === false ? "complete" : "pending";
}

export function useFolderMap() {
  const [points, setPoints] = useState<{ snapshot?: OpenFolderResult; items: GeoPoint[]; scan: GpsScan }>({
    items: [], scan: "pending",
  });
  const onSaved = useCallback((saved: PositionSaved) => {
    const { folder, latitude, longitude } = saved;
    if (latitude == null || longitude == null) return;
    const changed = new Set(saved.paths);
    setPoints((current) => current.snapshot?.path !== folder ? current : ({
      ...current,
      items: [
        ...current.items.filter((p) => !changed.has(p.path)),
        ...saved.paths.map((path) => ({ path, name: fileName(path), latitude, longitude })),
      ],
    }));
  }, []);
  return { points, setPoints, onSaved };
}

export function useMapScan(snapshot: OpenFolderResult, showHidden: boolean,
  setPoints: ReturnType<typeof useFolderMap>["setPoints"],
  setOperation: (id:string, label:string | null) => void, notify: (message:string,error?:boolean)=>void) {
  const [requested, requestScan] = useState<string>();
  const revision = snapshot.location?.revision;
  const manual = snapshot.location?.provider === "onedrive" && snapshot.geo?.needsScan && snapshot.shots.length > 0;
  useEffect(() => {
    const currentFolder = snapshot.path;
    const scan = requested != null && requested === revision ? "pending" : initialGpsScan(snapshot);
    setPoints({ snapshot, items: snapshot.geo?.points ?? [], scan });
    if (!currentFolder || !snapshot.shots.length || scan !== "pending") return;
    let cancelled = false;
    async function scanFolderGps() {
      setOperation("gps", gpsScanStatus(currentFolder));
      try {
        const points = await folderGeoPoints(currentFolder, showHidden);
        if (!cancelled) {
          setPoints({ snapshot, items: points, scan: "complete" });
        }
      } catch (err: unknown) {
        if (!cancelled) {
          setPoints(current => ({ ...current, scan: "failed" }));
          notify(errorMessage(err),true);
        }
      } finally {
        if (!cancelled) {
          setOperation("gps", null);
        }
      }
    }
    void scanFolderGps();
    return () => {
      cancelled = true;
      setOperation("gps", null);
    };
  }, [snapshot, setOperation, showHidden, notify, setPoints, requested, revision]);

  return manual && requested !== revision ? () => requestScan(revision) : null;
}
