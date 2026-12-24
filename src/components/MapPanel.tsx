import { useCallback, useState } from "react";
import { OsmMap } from "../map/OsmMap";
import type { GeoPoint } from "../types";

type MapPanelProps = {
  points: GeoPoint[];
  selectedPath: string | null;
  emptyLabel: string;
  onSelectPoint?: (path: string) => void;
};

export function MapPanel({
  points,
  selectedPath,
  emptyLabel,
  onSelectPoint,
}: MapPanelProps) {
  const [tileError, setTileError] = useState(false);
  const onTileErrorChange = useCallback((failed: boolean) => {
    setTileError(failed);
  }, []);

  return (
    <div className="map-panel">
      <OsmMap
        points={points}
        selectedPath={selectedPath}
        onSelectPoint={onSelectPoint}
        onTileErrorChange={onTileErrorChange}
      />
      {points.length === 0 ? <p className="placeholder map-empty">{emptyLabel}</p> : null}
      {tileError ? (
        <div className="map-tile-error">
          <p className="placeholder">Map tiles could not be loaded.</p>
          {points.map((point) => (
            <p key={point.path} className="map-coords">
              {point.name}: {point.latitude}, {point.longitude}
            </p>
          ))}
        </div>
      ) : null}
    </div>
  );
}
