import { useEffect, useMemo, useState } from "react";
import { errorMessage } from "./backend";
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
    paths.length === 1 ? "Click the map to choose a position." : `Click the map to place ${paths.length} photos.`,
  );
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let cancelled = false;
    async function loadNearby() {
      if (!folder) {
        setMapReady(true);
        return;
      }
      try {
        const points = (await window.amba?.invoke("folder_geo_points", {
          path: folder,
          showHidden: false,
        })) as GeoPoint[] | undefined;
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

  const mapPoints = useMemo(() => {
    if (folderPoints.length > 0) {
      return folderPoints;
    }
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
    return [];
  }, [folderPoints, lastKnown]);

  async function save() {
    if (!picked) {
      setStatus("Click the map to choose a position.");
      return;
    }
    setSaving(true);
    try {
      const message = String(
        await window.amba?.invoke("set_photo_positions", {
          paths,
          latitude: picked.latitude,
          longitude: picked.longitude,
        }),
      );
      writeLastPhotoPosition(picked);
      await window.amba?.invoke("position_editor_done", {
        saved: true,
        message,
        paths,
        latitude: picked.latitude,
        longitude: picked.longitude,
      });
    } catch (err: unknown) {
      setStatus(errorMessage(err));
      setSaving(false);
    }
  }

  async function cancel() {
    await window.amba?.invoke("position_editor_done", { saved: false });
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
        <button type="button" onClick={() => void save()} disabled={saving || !picked}>
          Save
        </button>
        <button type="button" onClick={() => void cancel()} disabled={saving}>
          Cancel
        </button>
      </header>
      <div className="position-editor-map">
        {mapReady ? (
          <OsmMap
            points={mapPoints}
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
      <p className="position-editor-status">{status}</p>
    </div>
  );
}
