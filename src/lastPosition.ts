export type PhotoPosition = {
  latitude: number;
  longitude: number;
};

const LAST_POSITION_KEY = "amba.lastPhotoPosition";

export function readLastPhotoPosition(): PhotoPosition | null {
  try {
    const raw = window.localStorage.getItem(LAST_POSITION_KEY);
    if (!raw) {
      return null;
    }
    const parsed = JSON.parse(raw) as Partial<PhotoPosition>;
    if (
      typeof parsed.latitude === "number" &&
      typeof parsed.longitude === "number" &&
      Number.isFinite(parsed.latitude) &&
      Number.isFinite(parsed.longitude)
    ) {
      return { latitude: parsed.latitude, longitude: parsed.longitude };
    }
  } catch {
    return null;
  }
  return null;
}

export function writeLastPhotoPosition(position: PhotoPosition): void {
  window.localStorage.setItem(LAST_POSITION_KEY, JSON.stringify(position));
}
