import { useEffect, useRef, useState } from "react";
import L from "leaflet";
import "leaflet/dist/leaflet.css";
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
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mapRef = useRef<L.Map | null>(null);
  const markersRef = useRef<L.LayerGroup | null>(null);
  const [tileError, setTileError] = useState(false);

  useEffect(() => {
    if (!containerRef.current || mapRef.current) {
      return;
    }
    const map = L.map(containerRef.current, {
      zoomControl: true,
      attributionControl: true,
    }).setView([20, 0], 2);
    const tiles = L.tileLayer("https://tile.openstreetmap.org/{z}/{x}/{y}.png", {
      maxZoom: 19,
      attribution: "&copy; OpenStreetMap",
    });
    tiles.on("tileerror", () => setTileError(true));
    tiles.on("tileload", () => setTileError(false));
    tiles.addTo(map);
    markersRef.current = L.layerGroup().addTo(map);
    mapRef.current = map;

    const invalidate = () => {
      map.invalidateSize();
    };
    window.setTimeout(invalidate, 0);
    const observer = new ResizeObserver(invalidate);
    observer.observe(containerRef.current);
    window.addEventListener("resize", invalidate);

    return () => {
      observer.disconnect();
      window.removeEventListener("resize", invalidate);
      map.remove();
      mapRef.current = null;
      markersRef.current = null;
    };
  }, []);

  useEffect(() => {
    const map = mapRef.current;
    const markers = markersRef.current;
    if (!map || !markers) {
      return;
    }
    markers.clearLayers();
    if (points.length === 0) {
      map.setView([20, 0], 2);
      window.setTimeout(() => map.invalidateSize(), 0);
      return;
    }
    const latLngs: L.LatLngExpression[] = [];
    for (const point of points) {
      const marker = L.circleMarker([point.latitude, point.longitude], {
        radius: point.path === selectedPath ? 8 : 6,
        color: point.path === selectedPath ? "#ffffff" : "#0e639c",
        fillColor: point.path === selectedPath ? "#4fc3f7" : "#2196f3",
        fillOpacity: 0.9,
        weight: 2,
      });
      marker.bindTooltip(point.name);
      marker.on("click", () => onSelectPoint?.(point.path));
      marker.addTo(markers);
      latLngs.push([point.latitude, point.longitude]);
    }
    if (latLngs.length === 1) {
      map.setView(latLngs[0], 13);
    } else {
      map.fitBounds(L.latLngBounds(latLngs), { padding: [16, 16] });
    }
    window.setTimeout(() => map.invalidateSize(), 0);
  }, [points, selectedPath, onSelectPoint]);

  return (
    <div className="map-panel">
      <div ref={containerRef} className="map-canvas" />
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
