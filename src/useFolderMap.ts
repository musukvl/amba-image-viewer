import { gpsScanStatus } from "./status";
import { useCallback, useEffect, useState } from "react";
import { type PositionSaved, errorMessage, folderGeoPoints } from "./backend";
import { fileName } from "./transfer";
import type { GeoPoint } from "./types";

export function useFolderMap() {
  const [points, setPoints] = useState<{ folder: string; items: GeoPoint[] }>({
    folder: "",
    items: [],
  });
  const onSaved = useCallback((saved: PositionSaved) => {
    const { folder, latitude, longitude } = saved;
    if (latitude == null || longitude == null) return;
    const changed = new Set(saved.paths);
    setPoints((current) => ({
      folder,
      items: [
        ...(current.folder === folder
          ? current.items.filter((p) => !changed.has(p.path))
          : []),
        ...saved.paths.map((path) => ({ path, name: fileName(path), latitude, longitude })),
      ],
    }));
  }, []);
  return { points, setPoints, onSaved };
}

export function useMapScan(currentFolder: string, treeRefreshKey: number, showHidden: boolean,
  setPoints: ReturnType<typeof useFolderMap>["setPoints"],
  setOperation: (id:string, label:string | null) => void, notify: (message:string,error?:boolean)=>void) {
  useEffect(() => {
    let cancelled = false;
    async function scanFolderGps() {
      if (!currentFolder) {
        return;
      }
      setOperation("gps", gpsScanStatus(currentFolder));
      try {
        const points = await folderGeoPoints(currentFolder, showHidden);
        if (!cancelled) {
          setPoints({ folder: currentFolder, items: points });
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
  }, [currentFolder, treeRefreshKey, setOperation, showHidden, notify, setPoints]);

}
