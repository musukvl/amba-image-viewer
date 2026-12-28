export type Capabilities = {
  rename: boolean;
  remove: boolean;
  transfer: boolean;
  create: boolean;
  position: boolean;
  openWith: boolean;
};
export type LocationInfo = {
  identity: string;
  displayPath: string;
  parent: string;
  provider: "native" | "mounted" | "smb" | "portable" | "onedrive";
  revision: string;
  capabilities: Capabilities;
  children: Capabilities;
};

export type StorageLocation = { name: string; path: string };
export type TreeLocation = StorageLocation & {
  kind: "home" | "drive" | "storage" | "phone" | "server" | "cloud";
};

export type FolderEntry = {
  capabilities?: Capabilities;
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
  artifacts?: string[];
  metadataSidecars?: string[];
};

export type Histogram = {
  red: number[];
  green: number[];
  blue: number[];
  luminance: number[];
};

// These references are built once when accepting a Rust folder snapshot.
export type PhysicalEntry = Pick<FolderEntry, "capabilities" | "path" | "name" | "isDir" | "isJpeg" | "isArw" | "size" | "modifiedMs" | "createdMs" | "isHidden">;
export type Photoshot = { primary: PhysicalEntry; members: PhysicalEntry[] };
export type PreviewCard = FolderEntry & {
  source: PhysicalEntry;
  shot: Photoshot | null;
};

export type SelectionItem = {
  rowPath?: string;
  path: string;
  name: string;
  isDir: boolean;
  isJpeg: boolean;
};

export type RenameTarget = {
  path: string;
  name: string;
  kind: "file" | "folder" | "shot";
  /** Preview open before the folder context menu changed the selection. */
  viewerPath?: string;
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

export type MetadataGroup = {
  kind: "EXIF" | "XMP";
  source: string;
  fields: { name: string; value: string }[];
  warnings: string[];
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
  source: "embedded" | "os" | "generated" | "original" | "missing";
  error: string | null;
};

export type ConflictChoice = "replace" | "skip" | "keepBoth";

export type ReviewedFile = { path: string; revision: string };
export type TransferReview = {
  source: string;
  conflict: boolean;
  replaceBlocked?: string;
  members: ReviewedFile[];
  destinations: ReviewedFile[];
  obsolete: ReviewedFile[];
  copyOnly?: number[];
};
export type FileOutcome = {
  path: string;
  destination: string | null;
  status: "completed" | "failed" | "skipped";
  step: string;
  code: string | null;
  error: string | null;
  recoveryPaths: string[];
  affectedFolders: string[];
};
export type PositionResult = { reviewed: ReviewedFile[]; outcomes: FileOutcome[] };
export type FileOpResult = {
  outcomes: FileOutcome[];
  message: string;
  partialFailure: string | null;
};
