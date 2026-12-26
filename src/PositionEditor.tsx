import { useEffect, useMemo, useState } from "react";
import {
  errorMessage,
  folderGeoPoints,
  previewPositions,
  savePhotoPositions,
  finishPositionEditor,
} from "./backend";
import { readLastPhotoPosition, writeLastPhotoPosition } from "./lastPosition";
import { OsmMap } from "./map/OsmMap";
import type { GeoPoint } from "./types";
import "./App.css";

function queryValue(name: string): string {
  return new URLSearchParams(window.location.search).get(name) ?? "";
}

function selectedPaths(): string[] {
  const raw = queryValue("paths");
  if (!raw) {
    return [];
  }
  try {
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? parsed.map(String) : [];
  } catch {
    return [];
  }
}

function queryPosition(): { latitude: number; longitude: number } | null {
  const latitudeRaw = queryValue("lastLatitude");
  const longitudeRaw = queryValue("lastLongitude");
  if (latitudeRaw && longitudeRaw) {
    const latitude = Number(latitudeRaw);
    const longitude = Number(longitudeRaw);
    if (Number.isFinite(latitude) && Number.isFinite(longitude)) {
      return { latitude, longitude };
    }
  }
  return readLastPhotoPosition();
}

export function PositionEditor() {
  const paths = useMemo(() => selectedPaths(), []);
  const folder = useMemo(() => queryValue("folder"), []);
  const lastKnown = useMemo(() => queryPosition(), []);
  const [picked, setPicked] = useState<{ latitude: number; longitude: number } | null>(null);
  const [folderPoints, setFolderPoints] = useState<GeoPoint[]>([]);
  const [mapReady, setMapReady] = useState(false);
  const [status, setStatus] = useState(
    paths.length === 1
      ? "Click the map to choose a position."
      : `Click the map to place ${paths.length} photos.`,
  );
  const [targets, setTargets] = useState<string[]>([]);
  useEffect(() => {
    void previewPositions(paths).then(setTargets, err => setStatus(errorMessage(err)));
  }, [paths]);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let cancelled = false;
    async function loadNearby() {
      if (!folder) {
        setMapReady(true);
        return;
      }
      try {
        const points = await folderGeoPoints(folder, queryValue("showHidden") === "true");
        if (!cancelled) {
          setFolderPoints(Array.isArray(points) ? points : []);
        }
      } catch {
        if (!cancelled) {
          setFolderPoints([]);
        }
      } finally {
        if (!cancelled) {
          setMapReady(true);
        }
      }
    }
    void loadNearby();
    return () => {
      cancelled = true;
    };
  }, [folder]);

  const fitPoints = useMemo(() => {
    if (lastKnown) {
      return [
        {
          path: "last-known",
          name: "Last known position",
          latitude: lastKnown.latitude,
          longitude: lastKnown.longitude,
        },
      ];
    }
    return folderPoints;
  }, [folderPoints, lastKnown]);
  const mapPoints = useMemo(
    () => folderPoints.filter((point) =>
      !lastKnown || point.latitude !== lastKnown.latitude || point.longitude !== lastKnown.longitude,
    ),
    [folderPoints, lastKnown],
  );

  async function save() {
    if (!picked) {
      setStatus("Click the map to choose a position.");
      return;
    }
    setSaving(true);
    try {
      const message = await savePhotoPositions(paths, picked.latitude, picked.longitude);
      writeLastPhotoPosition(picked);
      await finishPositionEditor({
        folder,
        message,
        paths,
        latitude: picked.latitude,
        longitude: picked.longitude,
      });
    } catch (err: unknown) {
      setStatus(errorMessage(err).replace(/^Error invoking remote method 'amba:invoke': (?:Error: )?/, ""));
      setSaving(false);
    }
  }

  async function cancel() {
    await finishPositionEditor();
  }

  return (
    <div className="position-editor">
      <header className="position-editor-bar">
        <strong>Set position</strong>
        <span>
          {picked
            ? `${picked.latitude.toFixed(6)}, ${picked.longitude.toFixed(6)}`
            : "No position chosen"}
        </span>
        <button type="button" onClick={() => void save()} disabled={saving || !picked || !targets.length}>
          Save
        </button>
        <button type="button" onClick={() => void cancel()} disabled={saving}>
          Cancel
        </button>
      </header>
      <details className="position-editor-status" open={targets.length <= 4}>
        <summary>Files affected by Save ({targets.length})</summary>
        {targets.map(path => <div key={path}>{path}</div>)}
      </details>
      <div className="position-editor-map">
        {mapReady ? (
          <OsmMap
            points={mapPoints}
            fitPoints={fitPoints}
            selectedPath={null}
            picked={picked}
            onPick={(latitude, longitude) => {
              setPicked({ latitude, longitude });
              setStatus("Position chosen. Save to write it to the selected photos.");
            }}
          />
        ) : (
          <p className="placeholder">Loading nearby photo positions…</p>
        )}
      </div>
      <p className="position-editor-status" role="status">
        {saving ? "Saving photo positions…" : status}
      </p>
    </div>
  );
}
