import { gpsScanStatus } from "./status";
import { useCallback, useEffect, useState } from "react";
import { type OpenFolderResult, type PositionSaved, errorMessage, folderGeoPoints } from "./backend";
import { fileName } from "./transfer";
import type { GeoPoint } from "./types";

export function useFolderMap() {
  const [points, setPoints] = useState<{ snapshot?: OpenFolderResult; items: GeoPoint[] }>({
    items: [],
  });
  const onSaved = useCallback((saved: PositionSaved) => {
    const { folder, latitude, longitude } = saved;
    if (latitude == null || longitude == null) return;
    const changed = new Set(saved.paths);
    setPoints((current) => current.snapshot?.path !== folder ? current : ({
      snapshot: current.snapshot,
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
  useEffect(() => {
    const currentFolder = snapshot.path;
    setPoints({ snapshot, items: snapshot.geo?.points ?? [] });
    if (!currentFolder || !snapshot.shots.length || snapshot.geo?.needsScan === false) return;
    let cancelled = false;
    async function scanFolderGps() {
      setOperation("gps", gpsScanStatus(currentFolder));
      try {
        const points = await folderGeoPoints(currentFolder, showHidden);
        if (!cancelled) {
          setPoints({ snapshot, items: points });
        }
      } catch (err: unknown) {
        if (!cancelled) {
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
  }, [snapshot, setOperation, showHidden, notify, setPoints]);

}
