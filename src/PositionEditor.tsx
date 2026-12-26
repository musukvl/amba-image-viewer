import { useEffect, useMemo, useState } from "react";
import { formatPath } from "./format";
import {
  errorMessage,
  observeNearbyPositions, rememberPositionPick, photoGeoPoint,
  previewPositions, reportPositionProgress,
  savePhotoPositions,
  finishPositionEditor,
} from "./backend";
import { positionView } from "../electron/position-cache";
import { type PhotoPosition, readLastPhotoPosition, writeLastPhotoPosition } from "./lastPosition";
import { OsmMap } from "./map/OsmMap";
import type { GeoPoint, ReviewedFile, FileOutcome } from "./types";
import "./App.css";

function queryValue(name: string): string {
  return new URLSearchParams(window.location.search).get(name) ?? "";
}

function queryJson<T>(name: string): T | null {
  try {
    return JSON.parse(queryValue(name)) as T | null;
  } catch {
    return null;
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
  const paths = useMemo(() => queryJson<string[]>("paths") ?? [], []);
  const folder = useMemo(() => queryValue("folder"), []);
  const lastKnown = useMemo(() => queryPosition(), []);
  const folderPick = useMemo(() => queryJson<PhotoPosition>("folderPick"), []);
  const [photo, setPhoto] = useState(() => queryJson<GeoPoint>("selected"));
  const [picked, setPicked] = useState<PhotoPosition | null>(null);
  const [folderPoints, setFolderPoints] = useState<GeoPoint[]>([]);
  const showHidden = queryValue("showHidden") === "true";
  const [status, setStatus] = useState(
    paths.length === 1
      ? "Click the map to choose a position."
      : `Click the map to place ${paths.length} photos.`,
  );
  const [targets, setTargets] = useState<ReviewedFile[]>([]);
  const [results, setResults] = useState<FileOutcome[]>([]);
  const failed = results.filter(r => r.status === "failed");
  const [checking, setChecking] = useState(true);
  useEffect(() => {
    let active = true;
    queueMicrotask(() => {
      if (!active) return;
      void previewPositions(paths).then(setTargets, err => setStatus(errorMessage(err)))
        .finally(() => setChecking(false));
    });
    return () => { active = false; };
  }, [paths]);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    const stop = observeNearbyPositions(folder, showHidden, (points, refreshed) => {
      setFolderPoints(points);
      if (refreshed) {
        active = false;
        setPhoto(null);
      }
    });
    queueMicrotask(() => {
      if (!active || paths.length !== 1 || queryValue("lookup") !== "true") return;
      void photoGeoPoint(paths[0], showHidden).then(point => {
        if (active && point) setPhoto(point);
      }, () => { /* Keep the fallback while the main scan finishes. */ });
    });
    return () => { active = false; stop(); };
  }, [folder, showHidden, paths]);

  const { selected, center } = useMemo(
    () => positionView(paths, folderPoints, folderPick ?? undefined, lastKnown, photo),
    [paths, folderPoints, folderPick, lastKnown, photo],
  );
  const fitPoints = useMemo(() => center
    ? [{ path: "center", name: "", latitude: center.latitude, longitude: center.longitude }]
    : [], [center]);
  const mapPoints = useMemo(() => selected
    ? [...folderPoints.filter(point => point.path !== selected.path), selected]
    : folderPoints, [folderPoints, selected]);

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
      if (count === updated.length) {
        await finishPositionEditor({ folder, message, paths, ...picked });
      } else {
        setStatus(message);
        setSaving(false);
        if (outcomes.some(r => r.status === "completed")) {
          await reportPositionProgress({ folder, message, paths: outcomes.filter(r => r.status === "completed").map(r => r.path),
            latitude: null, longitude: null });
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
            : selected
              ? `Current position · ${selected.latitude.toFixed(6)}, ${selected.longitude.toFixed(6)}`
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
        <summary>{checking ? "Checking files…" : `Files affected by Save (${results.length || targets.length})`}</summary>
        {results.length ? results.map(r => <div key={r.path}>
          {r.status} · {formatPath(r.path)} {r.error && `(${r.step}) ${r.error}`} {r.recoveryPaths.map(formatPath).join(", ")}
        </div>) : targets.map(({path}) => <div key={path}>{formatPath(path)}</div>)}
      </details>
      <div className="position-editor-map">
        <OsmMap
          points={mapPoints}
          fitPoints={fitPoints}
          selectedPath={selected?.path ?? null}
          picked={picked}
          onPick={(latitude, longitude) => {
            if (saving || results.length) return;
            setPicked({ latitude, longitude });
            writeLastPhotoPosition({ latitude, longitude });
            void rememberPositionPick(folder, showHidden, latitude, longitude);
            setStatus("Position chosen. Save to write it to the selected photos.");
          }}
        />
      </div>
      <p className="position-editor-status" role="status">
        {saving ? "Saving photo positions…" : status}
      </p>
    </div>
  );
}
