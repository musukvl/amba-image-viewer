export type StorageLocation = { name: string; path: string };
export type TreeLocation = StorageLocation & {
  kind: "home" | "drive" | "storage" | "phone" | "server";
};

export type FolderEntry = {
  name: string;
  path: string;
  isDir: boolean;
  isJpeg: boolean;
  isHidden: boolean;
  size: number;
  modifiedMs: number | null;
  createdMs: number | null;
  isArw?: boolean;
  isPhotoshot?: boolean;
  isRendering?: boolean;
  displayPath?: string | null;
  members?: string[];
};

export type Histogram = {
  red: number[];
  green: number[];
  blue: number[];
  luminance: number[];
};

export type SelectionItem = {
  path: string;
  name: string;
  isDir: boolean;
  isJpeg: boolean;
};

export type RenameTarget = {
  path: string;
  name: string;
  kind: "file" | "folder" | "shot";
};

export type FileMetadata = {
  name: string;
  path: string;
  isDir: boolean;
  isJpeg: boolean;
  size: number;
  createdMs: number | null;
  modifiedMs: number | null;
  sidecarPath: string | null;
  width: number | null;
  height: number | null;
  colorSpace: string | null;
  bitDepth: number | null;
  dateTimeOriginal: string | null;
  cameraMake: string | null;
  cameraModel: string | null;
  lensModel: string | null;
  exposureTime: string | null;
  fNumber: string | null;
  iso: string | null;
  focalLength: string | null;
  orientation: string | null;
  software: string | null;
  latitude: number | null;
  longitude: number | null;
  altitude: number | null;
  title: string | null;
  description: string | null;
  rating: string | null;
  label: string | null;
  keywords: string[];
  xmpError: string | null;
};

export type GeoPoint = {
  path: string;
  name: string;
  latitude: number;
  longitude: number;
};

export type ThumbnailResult = {
  revision?: string;
  path: string;
  url: string | null;
  source: "embedded" | "os" | "generated" | "missing";
  error: string | null;
};

export type ConflictChoice = "replace" | "skip" | "keepBoth";

export type FileOpResult = {
  message: string;
  partialFailure: string | null;
};
