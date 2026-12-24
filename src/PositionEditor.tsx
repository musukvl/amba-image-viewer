import { useMemo, useState } from "react";
import { errorMessage } from "./backend";
import { OsmMap } from "./map/OsmMap";
import "./App.css";

function selectedPaths(): string[] {
  const raw = new URLSearchParams(window.location.search).get("paths");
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

export function PositionEditor() {
  const paths = useMemo(() => selectedPaths(), []);
  const [picked, setPicked] = useState<{ latitude: number; longitude: number } | null>(null);
  const [status, setStatus] = useState(
    paths.length === 1 ? "Click the map to choose a position." : `Click the map to place ${paths.length} photos.`,
  );
  const [saving, setSaving] = useState(false);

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
      await window.amba?.invoke("position_editor_done", { saved: true, message });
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
        <OsmMap
          points={
            picked
              ? [
                  {
                    path: "picked",
                    name: "Selected position",
                    latitude: picked.latitude,
                    longitude: picked.longitude,
                  },
                ]
              : []
          }
          selectedPath="picked"
          picked={picked}
          onPick={(latitude, longitude) => {
            setPicked({ latitude, longitude });
            setStatus("Position chosen. Save to write it to the selected photos.");
          }}
        />
      </div>
      <p className="position-editor-status">{status}</p>
    </div>
  );
}
