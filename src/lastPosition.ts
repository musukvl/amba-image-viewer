export type PhotoPosition = {
  latitude: number;
  longitude: number;
};

const LAST_POSITION_KEY = "amba.lastPickedPosition";

export function readLastPhotoPosition(): PhotoPosition | null {
  try {
    const raw = window.localStorage.getItem(LAST_POSITION_KEY) ?? window.localStorage.getItem("amba.lastPhotoPosition");
    if (!raw) {
      return null;
    }
    const parsed = JSON.parse(raw) as Partial<PhotoPosition>;
    if (
      typeof parsed.latitude === "number" &&
      typeof parsed.longitude === "number" &&
      Math.abs(parsed.latitude) <= 90 &&
      Math.abs(parsed.longitude) <= 180
    ) {
      return { latitude: parsed.latitude, longitude: parsed.longitude };
    }
  } catch {
    return null;
  }
  return null;
}

export function writeLastPhotoPosition(position: PhotoPosition): void {
  try {
    window.localStorage.setItem(LAST_POSITION_KEY, JSON.stringify(position));
  } catch {
    // The session pick is still available when local storage is unavailable.
  }
}
