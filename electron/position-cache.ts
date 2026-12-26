type Position = { latitude: number; longitude: number };
type Point = Position & { path: string; name: string };
type Entry = { points: Point[]; picked?: Position; scan?: symbol; needsScan?: boolean };

// Both the initial view and late marker updates use selection order.
export function positionView(paths: string[], points: Point[], picked?: Position,
  lastKnown?: Position | null, photo?: Point | null) {
  let selected: Point | undefined;
  if (paths.length === 1) {
    selected = points.find(point => point.path === paths[0]) ?? (photo?.path === paths[0] ? photo : undefined);
  } else if (paths.length) {
    const byPath = new Map(points.map(point => [point.path, point]));
    if (photo && !byPath.has(photo.path)) byPath.set(photo.path, photo);
    for (const path of paths) {
      selected = byPath.get(path);
      if (selected) break;
    }
  }
  return { selected, center: selected ?? picked ?? points[points.length - 1] ?? lastKnown };
}

// The editor is a new renderer on every open. Keep recent map data in the
// desktop process so closing a window never forces a new GPS scan.
export class PositionCache {
  private entries = new Map<string, Entry>();

  private entry(folder: string, showHidden: boolean) {
    const key = JSON.stringify([folder, showHidden]);
    const entry: Entry = this.entries.get(key) ?? { points: [] };
    this.entries.delete(key);
    this.entries.set(key, entry);
    if (this.entries.size > 32) this.entries.delete(this.entries.keys().next().value!);
    return entry;
  }

  startScan(folder: string, showHidden: boolean) {
    const entry = this.entry(folder, showHidden);
    const scan = Symbol();
    entry.scan = scan;
    return (points: Point[], needsScan = false) => {
      if (entry.scan !== scan || this.entries.get(JSON.stringify([folder, showHidden])) !== entry) return false;
      entry.points = points;
      entry.needsScan = needsScan;
      return true;
    };
  }

  points(folder: string, showHidden: boolean) {
    return this.entry(folder, showHidden).points;
  }

  pick(folder: string, showHidden: boolean, position: Position) {
    this.entry(folder, showHidden).picked = position;
  }

  view(folder: string, showHidden: boolean, paths: string[], photo?: Point) {
    const { points, picked, needsScan } = this.entry(folder, showHidden);
    return { ...positionView(paths, points, picked, undefined, photo), picked, needsScan };
  }
}
