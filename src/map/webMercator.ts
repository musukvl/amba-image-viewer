/** Web Mercator helpers for a 256px OSM tile pyramid. */

export const TILE_SIZE = 256;
export const MIN_ZOOM = 2;
export const MAX_ZOOM = 19;
const MAX_LATITUDE = 85.05112878;

export type LonLat = {
  lon: number;
  lat: number;
};

export type WorldPoint = {
  x: number;
  y: number;
};

export function clampLatitude(lat: number): number {
  return Math.min(MAX_LATITUDE, Math.max(-MAX_LATITUDE, lat));
}

export function wrapLongitude(lon: number): number {
  const wrapped = ((lon + 180) % 360 + 360) % 360 - 180;
  return wrapped === -180 ? 180 : wrapped;
}

export function worldSize(zoom: number): number {
  return TILE_SIZE * 2 ** zoom;
}

export function lonLatToWorld(lon: number, lat: number, zoom: number): WorldPoint {
  const size = worldSize(zoom);
  const clampedLat = clampLatitude(lat);
  const x = ((wrapLongitude(lon) + 180) / 360) * size;
  const sin = Math.sin((clampedLat * Math.PI) / 180);
  const y = (0.5 - Math.log((1 + sin) / (1 - sin)) / (4 * Math.PI)) * size;
  return { x, y };
}

export function worldToLonLat(x: number, y: number, zoom: number): LonLat {
  const size = worldSize(zoom);
  const lon = wrapLongitude((x / size) * 360 - 180);
  const mercator = Math.PI - (2 * Math.PI * y) / size;
  const lat = (180 / Math.PI) * Math.atan(Math.sinh(mercator));
  return { lon, lat: clampLatitude(lat) };
}

export function wrapTileX(x: number, zoom: number): number {
  const count = 2 ** zoom;
  return ((x % count) + count) % count;
}

export type MapView = {
  lat: number;
  lon: number;
  zoom: number;
};

export function zoomViewAtPoint(
  view: MapView,
  size: { width: number; height: number },
  point: { x: number; y: number },
  delta: number,
): MapView {
  const zoom = Math.round(view.zoom);
  const nextZoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom + delta));
  if (nextZoom === zoom || size.width < 8 || size.height < 8) {
    return { ...view, zoom: nextZoom };
  }

  const center = lonLatToWorld(view.lon, view.lat, zoom);
  const originX = center.x - size.width / 2;
  const unclampedOriginY = center.y - size.height / 2;
  const maxOriginY = Math.max(0, worldSize(zoom) - size.height);
  const originY = Math.min(maxOriginY, Math.max(0, unclampedOriginY));
  const worldX = originX + point.x;
  const worldY = originY + point.y;
  const scale = 2 ** (nextZoom - zoom);
  const nextCenter = worldToLonLat(
    worldX * scale - point.x + size.width / 2,
    worldY * scale - point.y + size.height / 2,
    nextZoom,
  );
  return { lat: nextCenter.lat, lon: nextCenter.lon, zoom: nextZoom };
}

export function viewForPoints(
  points: Array<{ latitude: number; longitude: number }>,
  size: { width: number; height: number },
  padding: number,
): MapView {
  if (points.length === 0) {
    return { lat: 20, lon: 0, zoom: MIN_ZOOM };
  }
  if (points.length === 1) {
    return {
      lat: points[0].latitude,
      lon: points[0].longitude,
      zoom: 13,
    };
  }

  let minLat = points[0].latitude;
  let maxLat = points[0].latitude;
  let minLon = points[0].longitude;
  let maxLon = points[0].longitude;
  for (const point of points) {
    minLat = Math.min(minLat, point.latitude);
    maxLat = Math.max(maxLat, point.latitude);
    minLon = Math.min(minLon, point.longitude);
    maxLon = Math.max(maxLon, point.longitude);
  }

  const lat = (minLat + maxLat) / 2;
  const span = longitudeBounds(points.map((point) => point.longitude));
  const lon = span.center;
  if (minLat === maxLat && span.min === span.max) {
    return { lat, lon, zoom: 13 };
  }

  const usableWidth = Math.max(1, size.width - padding * 2);
  const usableHeight = Math.max(1, size.height - padding * 2);
  for (let zoom = MAX_ZOOM; zoom >= MIN_ZOOM; zoom -= 1) {
    const west = lonLatToWorld(span.min, maxLat, zoom);
    const east = lonLatToWorld(span.max, minLat, zoom);
    const world = worldSize(zoom);
    let width = east.x - west.x;
    if (width < 0) {
      width += world;
    }
    const height = Math.abs(east.y - west.y);
    if (width <= usableWidth && height <= usableHeight) {
      return { lat, lon, zoom };
    }
  }
  return { lat, lon, zoom: MIN_ZOOM };
}

function longitudeBounds(longitudes: number[]): { min: number; max: number; center: number } {
  const wrapped = longitudes.map(wrapLongitude).sort((left, right) => left - right);
  if (wrapped.length === 0) {
    return { min: 0, max: 0, center: 0 };
  }
  let largestGap = wrapped[0] + 360 - wrapped[wrapped.length - 1];
  let gapIndex = wrapped.length - 1;
  for (let index = 0; index < wrapped.length - 1; index += 1) {
    const gap = wrapped[index + 1] - wrapped[index];
    if (gap > largestGap) {
      largestGap = gap;
      gapIndex = index;
    }
  }
  const min = wrapped[(gapIndex + 1) % wrapped.length];
  const max = wrapped[gapIndex];
  let span = max - min;
  if (span < 0) {
    span += 360;
  }
  return { min, max, center: wrapLongitude(min + span / 2) };
}
