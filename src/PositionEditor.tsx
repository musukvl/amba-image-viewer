import { useEffect, useMemo, useState } from "react";
import {
  errorMessage,
  folderGeoPoints,
  previewPositions, reportPositionProgress,
  savePhotoPositions,
  finishPositionEditor,
} from "./backend";
import { readLastPhotoPosition, writeLastPhotoPosition } from "./lastPosition";
import { OsmMap } from "./map/OsmMap";
import type { GeoPoint, ReviewedFile, FileOutcome } from "./types";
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
  const [targets, setTargets] = useState<ReviewedFile[]>([]);
  const [results, setResults] = useState<FileOutcome[]>([]);
  const failed = results.filter(r => r.status === "failed");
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
      const { reviewed, outcomes } = await savePhotoPositions(paths, picked.latitude, picked.longitude,
        targets, failed.length ? failed.map(r => r.path) : undefined);
      const all = new Map(results.map(r => [r.path, r]));
      for (const result of outcomes) all.set(result.path, result);
      const updated = [...all.values()];
      setResults(updated);
      setTargets(reviewed);
      const count = updated.filter(r => r.status === "completed").length;
      const message = `Set position on ${count} of ${updated.length} files`;
      if (count) writeLastPhotoPosition(picked);
      if (count === updated.length) {
        await finishPositionEditor({ folder, message, paths, ...picked });
      } else {
        setStatus(message);
        setSaving(false);
        if (outcomes.some(r => r.status === "completed")) {
          await reportPositionProgress({ folder, message, paths: outcomes.filter(r => r.status === "completed").map(r => r.path),
            latitude: null, longitude: null });
          void folderGeoPoints(folder, queryValue("showHidden") === "true").then(setFolderPoints, () => setFolderPoints([]));
        }
      }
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
          {failed.length ? "Retry failed files" : "Save"}
        </button>
        <button type="button" onClick={() => void cancel()} disabled={saving}>
          Cancel
        </button>
      </header>
      <details className="position-editor-status" open={!!results.length || targets.length <= 4}>
        <summary>Files affected by Save ({results.length || targets.length})</summary>
        {results.length ? results.map(r => <div key={r.path}>
          {r.status} · {r.path} {r.error && `(${r.step}) ${r.error}`} {r.recoveryPaths.join(", ")}
        </div>) : targets.map(({path}) => <div key={path}>{path}</div>)}
      </details>
      <div className="position-editor-map">
        {mapReady ? (
          <OsmMap
            points={mapPoints}
            fitPoints={fitPoints}
            selectedPath={null}
            picked={picked}
            onPick={(latitude, longitude) => {
              if (saving || results.length) return;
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
