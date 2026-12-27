import {
  PointerEvent as ReactPointerEvent,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { GeoPoint } from "../types";
import { TileRetries } from "./tileRetries";
import { visibleTiles, viewportOrigin } from "./visibleTiles";
import {
  MAX_ZOOM,
  MIN_ZOOM,
  lonLatToWorld,
  viewForPoints,
  worldToLonLat,
  zoomViewAtPoint,
  type MapView,
} from "./webMercator";

type OsmMapProps = {
  points: GeoPoint[];
  fitPoints?: GeoPoint[];
  selectedPath: string | null;
  onSelectPoint?: (path: string) => void;
  onPick?: (latitude: number, longitude: number) => void;
  picked?: { latitude: number; longitude: number } | null;
  onTileErrorChange?: (failed: boolean) => void;
};

const FIT_PADDING = 16;

function pointsKey(points: GeoPoint[]): string {
  return points
    .map((point) => `${point.path}:${point.latitude}:${point.longitude}`)
    .join("|");
}

export function OsmMap({
  points,
  fitPoints = points,
  selectedPath,
  onSelectPoint,
  onPick,
  picked,
  onTileErrorChange,
}: OsmMapProps) {
  const pointerStart = useRef<{ x: number; y: number } | null>(null);
  const hostRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{ x: number; y: number; view: MapView } | null>(null);
  const editorInteracted = useRef(false);
  const fittedKeyRef = useRef<string>("");
  const [size, setSize] = useState({ width: 0, height: 0 });
  const [view, setView] = useState<MapView>({ lat: 20, lon: 0, zoom: MIN_ZOOM });
  const [tileStatus, setTileStatus] = useState<Record<string, "ok" | "error">>({});
  const wheelDeltaRef = useRef(0);
  const [versions, setVersions] = useState<Record<string, number>>({});
  const [retries] = useState(() => new TileRetries(url => {
    setVersions(current => ({ ...current, [url]: (current[url] ?? 0) + 1 }));
  }));
  useEffect(() => () => retries.retain(new Set()), [retries]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) {
      return;
    }
    const updateSize = () => {
      setSize({ width: host.clientWidth, height: host.clientHeight });
    };
    updateSize();
    const observer = new ResizeObserver(updateSize);
    observer.observe(host);
    return () => observer.disconnect();
  }, []);

  const key = pointsKey(fitPoints);
  useEffect(() => {
    // Late folder markers must not undo a pan, zoom or pick in the editor.
    if (editorInteracted.current) return;
    if (size.width < 8 || size.height < 8) {
      return;
    }
    if (fittedKeyRef.current === key && fittedKeyRef.current !== "") {
      return;
    }
    fittedKeyRef.current = key;
    setView(viewForPoints(fitPoints, size, FIT_PADDING));
  }, [key, fitPoints, size.height, size.width]);

  const zoom = Math.round(view.zoom);
  const center = lonLatToWorld(view.lon, view.lat, zoom);
  const origin = viewportOrigin(center.x, center.y, size.width, size.height, zoom);
  const tiles = useMemo(
    () =>
      size.width > 0 && size.height > 0
        ? visibleTiles({
            zoom,
            originX: origin.originX,
            originY: origin.originY,
            width: size.width,
            height: size.height,
          })
        : [],
    [origin.originX, origin.originY, size.height, size.width, zoom],
  );

  useEffect(() => {
    const visible = new Set(tiles.map(tile => tile.url));
    retries.retain(visible);
    function prune<T>(current: Record<string, T>) {
      if (Object.keys(current).every(url => visible.has(url))) return current;
      return Object.fromEntries(Object.entries(current).filter(([url]) => visible.has(url)));
    }
    setTileStatus(prune);
    setVersions(prune);
  }, [tiles, retries]);

  const hasErrors = tiles.some(tile => tileStatus[tile.url] === "error");
  const offline = hasErrors && !tiles.some(tile => tileStatus[tile.url] === "ok");
  useEffect(() => { onTileErrorChange?.(offline); }, [onTileErrorChange, offline]);

  function panBy(deltaX: number, deltaY: number, from: MapView) {
    const nextZoom = Math.round(from.zoom);
    const world = lonLatToWorld(from.lon, from.lat, nextZoom);
    const next = worldToLonLat(world.x - deltaX, world.y - deltaY, nextZoom);
    setView({ lat: next.lat, lon: next.lon, zoom: nextZoom });
  }

  function zoomBy(delta: number, point?: { x: number; y: number }) {
    setView((current) => {
      if (!point) {
        return {
          ...current,
          zoom: Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(current.zoom) + delta)),
        };
      }
      return zoomViewAtPoint(current, size, point, delta);
    });
  }

  function onPointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if ((event.target as HTMLElement).closest("button, a")) {
      return;
    }
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = { x: event.clientX, y: event.clientY, view };
    pointerStart.current = { x: event.clientX, y: event.clientY };
  }

  function onPointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = dragRef.current;
    if (!drag) {
      return;
    }
    panBy(event.clientX - drag.x, event.clientY - drag.y, drag.view);
  }

  function onPointerUp(event: ReactPointerEvent<HTMLDivElement>) {
    const start = pointerStart.current;
    dragRef.current = null;
    pointerStart.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    if (!onPick || !start) {
      return;
    }
    const moved = Math.hypot(event.clientX - start.x, event.clientY - start.y);
    if (moved > 4) {
      return;
    }
    const rect = event.currentTarget.getBoundingClientRect();
    const worldX = origin.originX + (event.clientX - rect.left);
    const worldY = origin.originY + (event.clientY - rect.top);
    const next = worldToLonLat(worldX, worldY, zoom);
    onPick(next.lat, next.lon);
  }

  return (
    <div
      ref={hostRef}
      className="osm-map"
      onPointerDownCapture={() => { if (onPick) editorInteracted.current = true; }}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onWheel={(event) => {
        event.preventDefault();
        if (onPick) editorInteracted.current = true;
        wheelDeltaRef.current += event.deltaY;
        if (Math.abs(wheelDeltaRef.current) < 40) {
          return;
        }
        const rect = event.currentTarget.getBoundingClientRect();
        zoomBy(wheelDeltaRef.current < 0 ? 1 : -1, {
          x: event.clientX - rect.left,
          y: event.clientY - rect.top,
        });
        wheelDeltaRef.current = 0;
      }}
    >
      <div className="osm-map-tiles">
        {tiles.map((tile) => (
          <img
            key={tile.key + "-" + (versions[tile.url] ?? 0)}
            className="osm-map-tile"
            src={tile.url}
            alt=""
            draggable={false}
            style={{ left: tile.left, top: tile.top }}
            onLoad={() => {
              retries.clear(tile.url);
              setTileStatus(current => current[tile.url] === "ok"
                ? current : { ...current, [tile.url]: "ok" });
            }}
            onError={() => {
              retries.failed(tile.url);
              setTileStatus(current => current[tile.url] === "error"
                ? current : { ...current, [tile.url]: "error" });
            }}
          />
        ))}
      </div>

      {picked ? (
        (() => {
          const world = lonLatToWorld(picked.longitude, picked.latitude, zoom);
          const left = world.x - origin.originX;
          const top = world.y - origin.originY;
          return (
            <span
              className="osm-map-marker selected osm-map-pick"
              style={{ left, top }}
            />
          );
        })()
      ) : null}
      {points.map((point) => {
        const world = lonLatToWorld(point.longitude, point.latitude, zoom);
        const left = world.x - origin.originX;
        const top = world.y - origin.originY;
        if (left < -12 || top < -12 || left > size.width + 12 || top > size.height + 12) {
          return null;
        }
        const selected = point.path === selectedPath;
        return (
          <button
            key={point.path}
            type="button"
            className={`osm-map-marker${selected ? " selected" : ""}`}
            title={point.name}
            style={{ left, top }}
            onClick={(event) => {
              event.stopPropagation();
              onSelectPoint?.(point.path);
            }}
          />
        );
      })}

      {hasErrors && <button className="osm-retry" type="button" onClick={() => retries.retryNow()}>
        {offline ? "Map unavailable · Retry" : "Retry missing tiles"}
      </button>}
      <div className="osm-map-zoom">
        <button type="button" aria-label="Zoom in" onClick={() => zoomBy(1)}>
          +
        </button>
        <button type="button" aria-label="Zoom out" onClick={() => zoomBy(-1)}>
          −
        </button>
      </div>
      <a
        className="osm-map-attribution"
        href="https://www.openstreetmap.org/copyright"
        target="_blank"
        rel="noreferrer"
      >
        © OpenStreetMap
      </a>
    </div>
  );
}
