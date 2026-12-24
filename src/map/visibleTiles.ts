import { TILE_SIZE, wrapTileX, worldSize } from "./webMercator";

export type VisibleTile = {
  key: string;
  url: string;
  left: number;
  top: number;
};

const OSM_TILE_TEMPLATE = "https://tile.openstreetmap.org/{z}/{x}/{y}.png";

export function osmTileUrl(zoom: number, x: number, y: number): string {
  return OSM_TILE_TEMPLATE.replace("{z}", String(zoom))
    .replace("{x}", String(x))
    .replace("{y}", String(y));
}

export function visibleTiles(options: {
  zoom: number;
  originX: number;
  originY: number;
  width: number;
  height: number;
}): VisibleTile[] {
  const { zoom, originX, originY, width, height } = options;
  const maxIndex = 2 ** zoom - 1;
  const startX = Math.floor(originX / TILE_SIZE) - 1;
  const endX = Math.floor((originX + width) / TILE_SIZE) + 1;
  const startY = Math.floor(originY / TILE_SIZE) - 1;
  const endY = Math.floor((originY + height) / TILE_SIZE) + 1;
  const tiles: VisibleTile[] = [];

  for (let tileY = startY; tileY <= endY; tileY += 1) {
    if (tileY < 0 || tileY > maxIndex) {
      continue;
    }
    for (let tileX = startX; tileX <= endX; tileX += 1) {
      const wrappedX = wrapTileX(tileX, zoom);
      tiles.push({
        key: `${zoom}/${wrappedX}/${tileY}/${tileX}`,
        url: osmTileUrl(zoom, wrappedX, tileY),
        left: tileX * TILE_SIZE - originX,
        top: tileY * TILE_SIZE - originY,
      });
    }
  }

  return tiles;
}

export function viewportOrigin(
  centerX: number,
  centerY: number,
  width: number,
  height: number,
  zoom: number,
): { originX: number; originY: number } {
  const size = worldSize(zoom);
  const originX = centerX - width / 2;
  const unclampedY = centerY - height / 2;
  const maxOriginY = Math.max(0, size - height);
  return {
    originX,
    originY: Math.min(maxOriginY, Math.max(0, unclampedY)),
  };
}
