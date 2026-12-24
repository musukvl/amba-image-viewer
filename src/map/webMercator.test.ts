import { describe, expect, it } from "vitest";
import { lonLatToWorld, zoomViewAtPoint, type MapView } from "./webMercator";
import { viewportOrigin } from "./visibleTiles";

function lonLatAtPoint(
  view: MapView,
  size: { width: number; height: number },
  point: { x: number; y: number },
) {
  const zoom = Math.round(view.zoom);
  const center = lonLatToWorld(view.lon, view.lat, zoom);
  const origin = viewportOrigin(center.x, center.y, size.width, size.height, zoom);
  return {
    x: origin.originX + point.x,
    y: origin.originY + point.y,
  };
}

describe("zoomViewAtPoint", () => {
  it("keeps the geographic point under the cursor after zooming in", () => {
    const view = { lat: 60.17, lon: 24.94, zoom: 10 };
    const size = { width: 400, height: 300 };
    const point = { x: 80, y: 60 };
    const before = lonLatAtPoint(view, size, point);
    const next = zoomViewAtPoint(view, size, point, 1);
    const after = lonLatAtPoint(next, size, point);

    expect(next.zoom).toBe(11);
    expect(after.x).toBeCloseTo(before.x * 2, 5);
    expect(after.y).toBeCloseTo(before.y * 2, 5);
  });

  it("keeps the center fixed when zooming at the viewport center", () => {
    const view = { lat: 60.17, lon: 24.94, zoom: 8 };
    const size = { width: 400, height: 300 };
    const next = zoomViewAtPoint(view, size, { x: 200, y: 150 }, 1);

    expect(next.lat).toBeCloseTo(view.lat, 6);
    expect(next.lon).toBeCloseTo(view.lon, 6);
  });
});
