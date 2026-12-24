import {
  PointerEvent as ReactPointerEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  DEFAULT_PANE_SIZES,
  PaneSizes,
  copyPaths,
  createFolder,
  desktopAvailable,
  errorMessage,
  folderGeoPoints,
  listDir,
  listNetwork,
  listRoots,
  loadAppInfo,
  loadStartupState,
  imageHistogram,
  loadThumbnail,
  movePaths,
  onFolderChanged,
  onFolderWatchError,
  onPositionSaved,
  openFolder,
  openPositionEditor,
  parentFolder,
  pathExists,
  readImageUrl,
  readMetadata,
  renamePath,
  saveShellState,
  trashPaths,
  watchFolder,
} from "./backend";
import { readLastPhotoPosition, writeLastPhotoPosition } from "./lastPosition";
import { AddressBar } from "./components/AddressBar";
import { ConflictDialog } from "./components/ConflictDialog";
import { ContextMenu } from "./components/ContextMenu";
import { FileInfo } from "./components/FileInfo";
import { FileTree } from "./components/FileTree";
import { FolderGrid } from "./components/FolderGrid";
import { JpegViewer } from "./components/JpegViewer";
import { MapPanel } from "./components/MapPanel";
import { MetadataPanel } from "./components/MetadataPanel";
import { RenameDialog } from "./components/RenameDialog";
import { StatusBar } from "./components/StatusBar";
import { TrashDialog } from "./components/TrashDialog";
import { AMBA_DRAG_TYPE, parentPath } from "./format";
import {
  actionableSelection as actionableSelectionItems,
  emptySelection,
  isFolderView,
  selectedItems,
  selectionAfterClick,
  selectionAfterContextMenu,
  selectionFromItems,
  type SelectionState,
} from "./selection";
import {
  folderName,
  folderStatus,
  gpsScanStatus,
  loadingHistogramStatus,
  loadingImageStatus,
  openingFolderStatus,
  operationsStatus,
  readingMetadataStatus,
  selectionStatus,
} from "./status";
import {
  detectConflicts,
  fileName,
  nextUntitledName,
  transferSummary,
  transferWasSkipped,
} from "./transfer";
import type {
  ConflictChoice,
  FileMetadata,
  FolderEntry,
  GeoPoint,
  Histogram,
  SelectionItem,
  ThumbnailResult,
} from "./types";
import "./App.css";

const MIN_PANE_WIDTH = 140;
const MIN_CENTER_WIDTH = 220;
const SPLITTER_WIDTH = 5;
const THUMB_CONCURRENCY = 4;

type ClipboardState = {
  mode: "copy" | "cut";
  paths: string[];
} | null;

type TransferState = {
  destDir: string;
  mode: "copy" | "cut";
  remaining: string[];
  applyRest: ConflictChoice | null;
  moved: number;
  skipped: number;
  partialFailure: string | null;
};

function clampPaneSizes(sizes: PaneSizes, windowWidth: number): PaneSizes {
  const available = Math.max(
    MIN_PANE_WIDTH * 2,
    windowWidth - MIN_CENTER_WIDTH - SPLITTER_WIDTH * 2,
  );
  let fileTreeWidth = Math.max(MIN_PANE_WIDTH, sizes.fileTreeWidth);
  let infoPanelWidth = Math.max(MIN_PANE_WIDTH, sizes.infoPanelWidth);
  if (fileTreeWidth + infoPanelWidth > available) {
    const overflow = fileTreeWidth + infoPanelWidth - available;
    const treeShare = fileTreeWidth / (fileTreeWidth + infoPanelWidth);
    fileTreeWidth = Math.max(MIN_PANE_WIDTH, fileTreeWidth - overflow * treeShare);
    infoPanelWidth = Math.max(MIN_PANE_WIDTH, available - fileTreeWidth);
  }
  return { fileTreeWidth, infoPanelWidth };
}

function toSelection(entry: FolderEntry): SelectionItem {
  return {
    path: entry.path,
    name: entry.name,
    isDir: entry.isDir,
    isJpeg: entry.isJpeg,
  };
}

function viewItemForTree(item: SelectionItem, shots: FolderEntry[]): SelectionItem {
  if (item.isDir) {
    return item;
  }
  const shot = shots.find(
    (entry) =>
      entry.path === item.path ||
      entry.displayPath === item.path ||
      (entry.members ?? []).includes(item.path),
  );
  return shot ? toSelection(shot) : item;
}

function App() {
  const [ready, setReady] = useState(false);
  const [appLabel, setAppLabel] = useState("Amba");
  const [homeFolder, setHomeFolder] = useState("");
  const [filesystemRoots, setFilesystemRoots] = useState<string[]>([]);
  const [networkRoots, setNetworkRoots] = useState<string[]>([]);
  const [currentFolder, setCurrentFolder] = useState("");
  const [addressValue, setAddressValue] = useState("");
  const [entries, setEntries] = useState<FolderEntry[]>([]);
  const [shots, setShots] = useState<FolderEntry[]>([]);
  const [shotCount, setShotCount] = useState(0);
  const [histogram, setHistogram] = useState<Histogram | null>(null);
  const [histogramError, setHistogramError] = useState<string | null>(null);
  const [histogramLoading, setHistogramLoading] = useState(false);
  const [selection, setSelection] = useState<SelectionState>(emptySelection());
  const [showHidden, setShowHidden] = useState(false);
  const [status, setStatus] = useState("Starting…");
  const [statusKind, setStatusKind] = useState<"info" | "error">("info");
  const [operations, setOperations] = useState<Record<string, string>>({
    startup: "starting",
  });
  const [paneSizes, setPaneSizes] = useState<PaneSizes>(DEFAULT_PANE_SIZES);
  const [metadata, setMetadata] = useState<FileMetadata | null>(null);
  const [geoPoints, setGeoPoints] = useState<GeoPoint[]>([]);
  const [geoEpoch, setGeoEpoch] = useState(0);
  const [thumbnails, setThumbnails] = useState<Record<string, ThumbnailResult>>({});
  const [imageSrc, setImageSrc] = useState<string | null>(null);
  const [imageError, setImageError] = useState<string | null>(null);
  const [clipboard, setClipboard] = useState<ClipboardState>(null);
  const [renameValue, setRenameValue] = useState<string | null>(null);
  const [renameTarget, setRenameTarget] = useState<SelectionItem | null>(null);
  const [conflictName, setConflictName] = useState<string | null>(null);
  const [applyConflictToRest, setApplyConflictToRest] = useState(false);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [trashTargets, setTrashTargets] = useState<SelectionItem[] | null>(null);
  const [treeRefreshKey, setTreeRefreshKey] = useState(0);
  const folderRequest = useRef(0);
  const folderGeoCache = useRef(new Map<string, GeoPoint[]>());
  const lastPhotoPosition = useRef(readLastPhotoPosition());
  const watchErrorRef = useRef<string | null>(null);
  const persistReady = useRef(false);
  const lastFolderRef = useRef<string | null>(null);
  const paneSizesRef = useRef(paneSizes);
  const dragRef = useRef<{
    pane: "tree" | "info";
    startX: number;
    startTree: number;
    startInfo: number;
  } | null>(null);
  const lastClickedPath = useRef<string | null>(null);
  const transferRef = useRef<TransferState | null>(null);
  const thumbnailsRef = useRef(thumbnails);
  const selected = selectedItems(selection);
  const setOperation = useCallback((id: string, message: string | null) => {
    setOperations((current) => {
      if (message == null) {
        if (!(id in current)) {
          return current;
        }
        const next = { ...current };
        delete next[id];
        return next;
      }
      if (current[id] === message) {
        return current;
      }
      return { ...current, [id]: message };
    });
  }, []);
  const selectedRef = useRef(selected);
  const currentFolderRef = useRef(currentFolder);
  const watchTimer = useRef<number | null>(null);
  const watchedPath = useRef<string | null>(null);

  paneSizesRef.current = paneSizes;
  thumbnailsRef.current = thumbnails;
  selectedRef.current = selected;
  currentFolderRef.current = currentFolder;

  const selectedPaths = useMemo(
    () => new Set(selected.map((item) => item.path)),
    [selected],
  );
  const jpegEntries = useMemo(() => shots.filter((entry) => entry.isJpeg), [shots]);
  const jpegScanKey = useMemo(
    () =>
      jpegEntries
        .map((entry) => `${entry.path}:${entry.modifiedMs ?? ""}:${entry.size}`)
        .join("|"),
    [jpegEntries],
  );
  const primary = selected.length === 1 ? selected[0] : null;
  const folderView = isFolderView(selection);
  const windowsDrives = filesystemRoots.filter((root) => /^[A-Za-z]:[\\/]?$/.test(root));
  const treeRoot =
    windowsDrives.length > 0
      ? windowsDrives.find(
          (root) =>
            currentFolder.toLowerCase().startsWith(root.slice(0, 2).toLowerCase()),
        ) || windowsDrives[0]
      : homeFolder &&
          currentFolder &&
          currentFolder !== homeFolder &&
          !currentFolder.startsWith(`${homeFolder}/`) &&
          !currentFolder.startsWith(`${homeFolder}\\`)
        ? currentFolder.startsWith("/")
          ? "/"
          : homeFolder
        : homeFolder || currentFolder;
  const localTreeRoots =
    windowsDrives.length > 0 ? windowsDrives : treeRoot ? [treeRoot] : [];
  const treeRoots = [
    ...localTreeRoots,
    ...networkRoots.filter((root) => !localTreeRoots.includes(root)),
  ];

  const persistState = useCallback(async () => {
    if (!persistReady.current || !desktopAvailable()) {
      return;
    }
    try {
      await saveShellState(lastFolderRef.current, paneSizesRef.current);
    } catch (err: unknown) {
      setStatusKind("error");
      setStatus(`Could not save layout: ${errorMessage(err)}`);
    }
  }, []);

  const refreshFolder = useCallback(
    async (path: string, keepSelection = true) => {
      const requestId = folderRequest.current + 1;
      folderRequest.current = requestId;
      setOperation("folder", openingFolderStatus(path));
      try {
      const opened = await openFolder(path, showHidden);
      if (requestId !== folderRequest.current) {
        return opened;
      }
      const folderChanged = opened.path !== currentFolderRef.current;
      setCurrentFolder(opened.path);
      setAddressValue(opened.path);
      setEntries(opened.entries);
      setShots(opened.shots ?? []);
      setShotCount(opened.shotCount ?? 0);
      setMetadata(null);
      if (folderChanged) {
        setGeoPoints([]);
      }
      lastFolderRef.current = opened.path;
      setTreeRefreshKey((value) => value + 1);
      if (watchedPath.current !== opened.path) {
        try {
          await watchFolder(opened.path);
          watchedPath.current = opened.path;
          watchErrorRef.current = null;
        } catch (err: unknown) {
          watchErrorRef.current = errorMessage(err);
          setStatusKind("error");
          setStatus(watchErrorRef.current);
        }
      }
      if (!keepSelection) {
        setSelection(emptySelection());
      } else {
        setSelection((current) => {
          const remaining = selectedItems(current).filter((item) =>
            opened.entries.some((entry) => entry.path === item.path) ||
            (opened.shots ?? []).some((entry) => entry.path === item.path),
          );
          return remaining.length === 0
            ? emptySelection()
            : selectionFromItems(remaining, isFolderView(current));
        });
      }
      return opened;
      } finally {
        if (requestId === folderRequest.current) {
          setOperation("folder", null);
        }
      }
    },
    [setOperation, showHidden],
  );

  const navigateTo = useCallback(
    async (path: string) => {
      try {
        const requestId = folderRequest.current + 1;
        const opened = await refreshFolder(path, false);
        if (requestId !== folderRequest.current) {
          return true;
        }
        setSelection(emptySelection());
        if (watchErrorRef.current) {
          setStatusKind("error");
          setStatus(watchErrorRef.current);
        } else {
          setStatusKind("info");
          setStatus(folderStatus(opened.entries, opened.shotCount));
        }
        persistReady.current = true;
        await persistState();
        return true;
      } catch (err: unknown) {
        setAddressValue(path);
        setStatusKind("error");
        setStatus(errorMessage(err));
        return false;
      }
    },
    [currentFolder, persistState, refreshFolder],
  );

  useEffect(() => {
    let cancelled = false;
    async function boot() {
      if (!desktopAvailable()) {
        setStatusKind("error");
        setStatus("Desktop backend unavailable");
        setOperation("startup", null);
        setReady(true);
        return;
      }
      try {
        const [info, startup, roots, network] = await Promise.all([
          loadAppInfo(),
          loadStartupState(),
          listRoots(),
          listNetwork().catch(() => [] as string[]),
        ]);
        if (cancelled) {
          return;
        }
        setAppLabel(`${info.name} ${info.version}`);
        setHomeFolder(startup.homeFolder);
        setFilesystemRoots(roots);
        setNetworkRoots(network);
        setPaneSizes(clampPaneSizes(startup.paneSizes, window.innerWidth));
        await navigateTo(startup.currentFolder);
        if (startup.lastFolderMissing) {
          setStatus("Last folder is unavailable; opened home folder");
        }
        setOperation("startup", null);
        setReady(true);
      } catch (err: unknown) {
        if (!cancelled) {
          setStatusKind("error");
          setStatus(errorMessage(err));
          setOperation("startup", null);
          setReady(true);
        }
      }
    }
    void boot();
    return () => {
      cancelled = true;
    };
    // Boot once.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!ready || !currentFolderRef.current) {
      return;
    }
    void refreshFolder(currentFolderRef.current, true).catch((err: unknown) => {
      setStatusKind("error");
      setStatus(errorMessage(err));
    });
  }, [ready, refreshFolder, showHidden]);

  useEffect(() => {
    if (!desktopAvailable()) {
      return;
    }
    let unlistenChanged: (() => void) | undefined;
    let unlistenWatchError: (() => void) | undefined;
    let unlistenPositionSaved: (() => void) | undefined;
    void onFolderChanged(() => {
      if (watchTimer.current != null) {
        window.clearTimeout(watchTimer.current);
      }
      watchTimer.current = window.setTimeout(() => {
        const folder = currentFolderRef.current;
        if (!folder) {
          return;
        }
        folderGeoCache.current.clear();
        setGeoEpoch((value) => value + 1);
        void refreshFolder(folder, true)
          .then(async (opened) => {
            if (selectedRef.current.length === 0) {
              setStatusKind("info");
              setStatus(folderStatus(opened.entries, opened.shotCount));
              return;
            }
            for (const item of selectedRef.current) {
              if (!(await pathExists(item.path))) {
                setSelection(emptySelection());
                setStatus("Selection cleared");
                break;
              }
            }
          })
          .catch((err: unknown) => {
            setStatusKind("error");
            setStatus(errorMessage(err));
          });
      }, 120);
    }).then((fn) => {
      unlistenChanged = fn;
    });
    void onPositionSaved((saved) => {
      folderGeoCache.current.clear();
      if (
        saved.paths.length > 0 &&
        saved.latitude != null &&
        saved.longitude != null
      ) {
        const latitude = saved.latitude;
        const longitude = saved.longitude;
        setGeoPoints((current) => {
          const remaining = current.filter((point) => !saved.paths.includes(point.path));
          return [
            ...remaining,
            ...saved.paths.map((path) => ({
              path,
              name: path.split(/[\\/]/).pop() || path,
              latitude,
              longitude,
            })),
          ];
        });
      }
      setGeoEpoch((value) => value + 1);
      const folder = currentFolderRef.current;
      if (!folder) {
        return;
      }
      void refreshFolder(folder, true)
        .then(() => {
          setStatusKind("info");
          setStatus(saved.message || "Position saved");
        })
        .catch((err: unknown) => {
          setStatusKind("error");
          setStatus(errorMessage(err));
        });
    }).then((fn) => {
      unlistenPositionSaved = fn;
    });
    void onFolderWatchError((message) => {
      setStatusKind("error");
      setStatus(message || "Could not watch folder");
    }).then((fn) => {
      unlistenWatchError = fn;
    });
    return () => {
      unlistenChanged?.();
      unlistenWatchError?.();
      unlistenPositionSaved?.();
      if (watchTimer.current != null) {
        window.clearTimeout(watchTimer.current);
      }
    };
  }, [refreshFolder]);

  useEffect(() => {
    function onResize() {
      setPaneSizes((current) => clampPaneSizes(current, window.innerWidth));
    }
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    if (!ready) {
      return;
    }
    const handle = window.setTimeout(() => {
      void persistState();
    }, 250);
    return () => window.clearTimeout(handle);
  }, [paneSizes, persistState, ready]);

  useEffect(() => {
    let cancelled = false;
    async function scanFolderGps() {
      if (!currentFolder) {
        return;
      }
      const cacheKey = `${currentFolder}\n${showHidden}\n${jpegScanKey}\n${geoEpoch}`;
      const cached = folderGeoCache.current.get(cacheKey);
      if (cached) {
        setGeoPoints(cached);
        setOperation("gps", null);
        return;
      }
      setOperation("gps", gpsScanStatus(currentFolder));
      try {
        const points = await folderGeoPoints(currentFolder, showHidden);
        if (!cancelled) {
          folderGeoCache.current.set(cacheKey, points);
          setGeoPoints(points);
        }
      } catch (err: unknown) {
        if (!cancelled) {
          setStatusKind("error");
          setStatus(errorMessage(err));
        }
      } finally {
        if (!cancelled) {
          setOperation("gps", null);
        }
      }
    }
    void scanFolderGps();
    return () => {
      cancelled = true;
      setOperation("gps", null);
    };
  }, [currentFolder, geoEpoch, jpegScanKey, setOperation, showHidden]);

  useEffect(() => {
    const selectedPoint = primary
      ? geoPoints.find((point) => point.path === primary.path)
      : undefined;
    const latest = selectedPoint ?? geoPoints[geoPoints.length - 1];
    if (!latest) {
      return;
    }
    lastPhotoPosition.current = {
      latitude: latest.latitude,
      longitude: latest.longitude,
    };
    writeLastPhotoPosition(lastPhotoPosition.current);
  }, [geoPoints, primary]);

  useEffect(() => {
    let cancelled = false;
    async function loadSideData() {
      if (!currentFolder) {
        return;
      }
      setMetadata(null);
      try {
        if (selected.length > 1) {
          if (!cancelled) {
            setMetadata(null);
          }
          return;
        }
        if (primary && !primary.isDir) {
          setOperation("metadata", readingMetadataStatus(primary.name));
          const next = await readMetadata(primary.path);
          if (!cancelled) {
            setMetadata(next);
            if (!folderView && next.width && next.height) {
              setStatusKind("info");
              setStatus(`${next.name}  ${next.width}×${next.height}`);
            }
          }
          return;
        }
        if (folderView) {
          setOperation("metadata", readingMetadataStatus(folderName(currentFolder)));
          const folderMeta = await readMetadata(currentFolder);
          if (!cancelled) {
            setMetadata(folderMeta);
          }
        }
      } catch (err: unknown) {
        if (!cancelled) {
          setStatusKind("error");
          setStatus(errorMessage(err));
        }
      } finally {
        if (!cancelled) {
          setOperation("metadata", null);
        }
      }
    }
    void loadSideData();
    return () => {
      cancelled = true;
      setOperation("metadata", null);
    };
  }, [currentFolder, folderView, primary, selected, setOperation, showHidden]);

  useEffect(() => {
    let cancelled = false;
    async function loadImage() {
      if (!primary?.isJpeg || folderView) {
        setImageSrc(null);
        setImageError(null);
        setOperation("image", null);
        return;
      }
      setImageSrc(null);
      setImageError(null);
      setOperation("image", loadingImageStatus(primary.name));
      try {
        const src = await readImageUrl(primary.path);
        if (!cancelled) {
          setImageSrc(src);
          setImageError(null);
        }
      } catch (err: unknown) {
        if (!cancelled) {
          setImageSrc(null);
          setImageError(errorMessage(err));
        }
      } finally {
        if (!cancelled) {
          setOperation("image", null);
        }
      }
    }
    void loadImage();
    return () => {
      cancelled = true;
      setOperation("image", null);
    };
  }, [folderView, jpegScanKey, primary, setOperation]);

  useEffect(() => {
    let cancelled = false;
    async function loadHistogram() {
      if (selected.length !== 1 || !primary?.isJpeg) {
        setHistogram(null);
        setHistogramError(null);
        setHistogramLoading(false);
        setOperation("histogram", null);
        return;
      }
      setHistogram(null);
      setHistogramError(null);
      setHistogramLoading(true);
      setOperation("histogram", loadingHistogramStatus(primary.name));
      try {
        const next = await imageHistogram(primary.path);
        if (!cancelled) {
          setHistogram(next);
          setHistogramError(null);
        }
      } catch (err: unknown) {
        if (!cancelled) {
          setHistogram(null);
          setHistogramError(errorMessage(err));
        }
      } finally {
        if (!cancelled) {
          setHistogramLoading(false);
          setOperation("histogram", null);
        }
      }
    }
    void loadHistogram();
    return () => {
      cancelled = true;
      setOperation("histogram", null);
    };
  }, [primary, selected.length, setOperation]);

  useEffect(() => {
    let cancelled = false;
    async function loadThumbs() {
      if (!folderView) {
        setOperation("thumbnails", null);
        return;
      }
      const pending = jpegEntries.filter((entry) => {
        const thumb = thumbnailsRef.current[entry.path];
        if (!thumb) {
          return true;
        }
        return thumb.path !== `${entry.path}:${entry.modifiedMs ?? ""}:${entry.size}`;
      });
      if (pending.length === 0) {
        setOperation("thumbnails", null);
        return;
      }
      setOperation("thumbnails", "loading thumbnails");
      let index = 0;
      const batch: Record<string, ThumbnailResult> = {};
      let flushTimer: number | null = null;
      function flushBatch() {
        flushTimer = null;
        const next = { ...batch };
        for (const key of Object.keys(batch)) {
          delete batch[key];
        }
        if (!cancelled && Object.keys(next).length > 0) {
          setThumbnails((current) => ({ ...current, ...next }));
        }
      }
      function queueThumb(path: string, thumb: ThumbnailResult) {
        batch[path] = thumb;
        if (flushTimer == null) {
          flushTimer = window.setTimeout(flushBatch, 32);
        }
      }
      async function worker() {
        while (!cancelled && index < pending.length) {
          const entry = pending[index];
          index += 1;
          try {
            const thumb = await loadThumbnail(entry.path);
            if (!cancelled) {
              queueThumb(entry.path, {
                ...thumb,
                path: `${entry.path}:${entry.modifiedMs ?? ""}:${entry.size}`,
              });
            }
          } catch (err: unknown) {
            if (!cancelled) {
              queueThumb(entry.path, {
                path: `${entry.path}:${entry.modifiedMs ?? ""}:${entry.size}`,
                url: null,
                source: "missing",
                error: errorMessage(err),
              });
            }
          }
        }
      }
      await Promise.all(
        Array.from({ length: Math.min(THUMB_CONCURRENCY, pending.length) }, () => worker()),
      );
      if (flushTimer != null) {
        window.clearTimeout(flushTimer);
      }
      flushBatch();
      if (!cancelled) {
        setOperation("thumbnails", null);
      }
    }
    void loadThumbs();
    return () => {
      cancelled = true;
      setOperation("thumbnails", null);
    };
  }, [folderView, jpegEntries, jpegScanKey, setOperation]);

  const loadChildren = useCallback(
    (path: string) => listDir(path, showHidden),
    [showHidden],
  );

  function updateStatusForSelection(next: SelectionItem[]) {
    setStatusKind("info");
    setStatus(
      selectionStatus({
        selection: selectionFromItems(next),
        entries,
        jpegEntries,
        metadata,
        shotCount,
      }),
    );
  }

  async function ensureCurrentFolderFor(item: SelectionItem) {
    if (item.isDir) {
      return;
    }
    const parent = parentPath(item.path);
    if (parent && parent !== currentFolder) {
      await refreshFolder(parent, true);
    }
  }

  function applySelection(
    item: SelectionItem,
    event: { ctrlKey: boolean; metaKey: boolean; shiftKey: boolean },
    ordered: SelectionItem[],
    stayInFolder = false,
  ) {
    const next = selectionAfterClick({
      item,
      current: selection,
      ordered,
      modifiers: event,
      lastClickedPath: lastClickedPath.current,
      stayInFolder,
    });
    lastClickedPath.current = next.lastClickedPath;
    setSelection(next.selection);
    updateStatusForSelection(selectedItems(next.selection));
  }

  function applyContextSelection(item: SelectionItem, stayInFolder = false) {
    const next = selectionAfterContextMenu({
      item,
      current: selection,
      stayInFolder,
    });
    if (next !== selection) {
      lastClickedPath.current = item.path;
      setSelection(next);
      updateStatusForSelection(selectedItems(next));
    }
  }

  async function openItem(item: SelectionItem) {
    if (item.isDir) {
      await navigateTo(item.path);
      return;
    }
    await ensureCurrentFolderFor(item);
    if (item.isJpeg) {
      setSelection(selectionFromItems([item]));
      setStatus(item.name);
    }
  }

  function onSplitterPointerDown(
    pane: "tree" | "info",
    event: ReactPointerEvent<HTMLDivElement>,
  ) {
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = {
      pane,
      startX: event.clientX,
      startTree: paneSizes.fileTreeWidth,
      startInfo: paneSizes.infoPanelWidth,
    };
  }

  function onSplitterPointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = dragRef.current;
    if (!drag) {
      return;
    }
    const delta = event.clientX - drag.startX;
    const next =
      drag.pane === "tree"
        ? {
            fileTreeWidth: drag.startTree + delta,
            infoPanelWidth: drag.startInfo,
          }
        : {
            fileTreeWidth: drag.startTree,
            infoPanelWidth: drag.startInfo - delta,
          };
    setPaneSizes(clampPaneSizes(next, window.innerWidth));
  }

  function onSplitterPointerUp(event: ReactPointerEvent<HTMLDivElement>) {
    if (!dragRef.current) {
      return;
    }
    dragRef.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    void persistState();
  }

  async function finishTransfer(state: TransferState) {
    transferRef.current = null;
    setConflictName(null);
    setStatusKind(state.partialFailure ? "error" : "info");
    setStatus(state.partialFailure ?? transferSummary(state.mode, state.moved, state.skipped));
    if (state.mode === "cut") {
      setClipboard(null);
    }
    await refreshFolder(currentFolderRef.current, true);
  }

  async function continueTransfer(choice?: ConflictChoice) {
    const state = transferRef.current;
    if (!state) {
      return;
    }
    if (choice && applyConflictToRest) {
      state.applyRest = choice;
    }
    while (state.remaining.length > 0) {
      const source = state.remaining[0];
      const conflicts = await detectConflicts([source], state.destDir);
      let itemChoice: ConflictChoice = "keepBoth";
      if (conflicts.length > 0) {
        if (state.applyRest) {
          itemChoice = state.applyRest;
        } else if (choice) {
          itemChoice = choice;
          choice = undefined;
        } else {
          setConflictName(fileName(source));
          setApplyConflictToRest(false);
          return;
        }
      }
      state.remaining.shift();
      try {
        const result =
          state.mode === "copy"
            ? await copyPaths([source], state.destDir, itemChoice)
            : await movePaths([source], state.destDir, itemChoice);
        if (transferWasSkipped(result.message)) {
          state.skipped += 1;
        } else {
          state.moved += 1;
        }
        if (result.partialFailure) {
          state.partialFailure = result.partialFailure;
        }
      } catch (err: unknown) {
        transferRef.current = null;
        setConflictName(null);
        setStatusKind("error");
        setStatus(errorMessage(err));
        return;
      }
    }
    await finishTransfer(state);
  }

  async function startTransfer(sources: string[], destDir: string, mode: "copy" | "cut") {
    if (sources.length === 0 || transferRef.current) {
      return;
    }
    transferRef.current = {
      destDir,
      mode,
      remaining: [...sources],
      applyRest: null,
      moved: 0,
      skipped: 0,
      partialFailure: null,
    };
    await continueTransfer();
  }

  async function pasteInto(destDir: string) {
    if (!clipboard) {
      return;
    }
    await startTransfer(clipboard.paths, destDir, clipboard.mode);
  }

  function actionableSelection(items: SelectionItem[] = selected): SelectionItem[] {
    return actionableSelectionItems(items, currentFolder);
  }

  function runTrash() {
    const targets = actionableSelection();
    if (targets.length === 0) {
      return;
    }
    setTrashTargets(targets);
  }

  async function confirmTrash() {
    if (!trashTargets || trashTargets.length === 0) {
      setTrashTargets(null);
      return;
    }
    const targets = trashTargets;
    setTrashTargets(null);
    try {
      const result = await trashPaths(targets.map((item) => item.path));
      setStatusKind(result.partialFailure ? "error" : "info");
      setStatus(result.partialFailure ?? result.message);
      setSelection(emptySelection());
      await refreshFolder(currentFolder, false);
    } catch (err: unknown) {
      setStatusKind("error");
      setStatus(errorMessage(err));
    }
  }

  async function beginRename(item: SelectionItem | null = primary) {
    if (!item || (item.isDir && item.path === currentFolder)) {
      return;
    }
    setRenameTarget(item);
    setRenameValue(item.name);
  }

  async function commitRename() {
    if (!renameTarget || renameValue == null) {
      return;
    }
    try {
      const nextName = renameValue.trim();
      const wasPrimary = primary?.path === renameTarget.path;
      const stayInFolder = folderView;
      const result = await renamePath(renameTarget.path, nextName);
      setRenameValue(null);
      setRenameTarget(null);
      setStatusKind(result.partialFailure ? "error" : "info");
      setStatus(result.partialFailure ?? result.message);
      const opened = await refreshFolder(currentFolder, true);
      if (wasPrimary) {
        const renamed =
          opened.shots.find((entry) => entry.name === nextName) ??
          opened.entries.find((entry) => entry.name === nextName);
        if (renamed) {
          setSelection(selectionFromItems([toSelection(renamed)], stayInFolder));
        }
      }
    } catch (err: unknown) {
      setStatusKind("error");
      setStatus(errorMessage(err));
    }
  }

  async function beginNewFolder() {
    try {
      const listing = await listDir(currentFolder, true);
      const name = nextUntitledName(listing.map((entry) => entry.name));
      const result = await createFolder(currentFolder, name);
      setStatus(result.message);
      const opened = await refreshFolder(currentFolder, true);
      const created = opened.entries.find((entry) => entry.name === name);
      if (created) {
        const item = toSelection(created);
        setSelection(selectionFromItems([item], true));
        await beginRename(item);
      }
    } catch (err: unknown) {
      setStatusKind("error");
      setStatus(errorMessage(err));
    }
  }

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      const typingTarget =
        target &&
        (target.tagName === "TEXTAREA" ||
          (target.tagName === "INPUT" && (target as HTMLInputElement).type !== "checkbox"));
      if (typingTarget) {
        return;
      }
      if (renameValue != null || conflictName || trashTargets || menu) {
        return;
      }
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      if (key === "h" && mod) {
        event.preventDefault();
        setShowHidden((value) => !value);
      } else if (key === "a" && mod) {
        event.preventDefault();
        const items = folderView ? jpegEntries.map(toSelection) : entries.map(toSelection);
        setSelection(selectionFromItems(items, true));
        setStatus(`${items.length} selected`);
      } else if (key === "c" && mod) {
        const paths = actionableSelection().map((item) => item.path);
        if (paths.length > 0) {
          setClipboard({ mode: "copy", paths });
        }
      } else if (key === "x" && mod) {
        const paths = actionableSelection().map((item) => item.path);
        if (paths.length > 0) {
          setClipboard({ mode: "cut", paths });
        }
      } else if (key === "v" && mod) {
        void pasteInto(currentFolder);
      } else if (event.key === "Delete") {
        void runTrash();
      } else if (event.key === "F2") {
        void beginRename();
      } else if (key === "p" && mod && event.shiftKey) {
        event.preventDefault();
        const paths = selected.filter((item) => item.isJpeg).map((item) => item.path);
        if (paths.length > 0) {
          const selectedPoint = primary
            ? geoPoints.find((point) => point.path === primary.path)
            : undefined;
          const latest = selectedPoint ?? geoPoints[geoPoints.length - 1] ?? lastPhotoPosition.current;
          void openPositionEditor(paths, currentFolder, latest).catch((err: unknown) => {
            setStatusKind("error");
            setStatus(errorMessage(err));
          });
        }
      } else if (event.key === "Enter" && primary) {
        void openItem(primary);
      } else if (event.key === "Backspace" || (event.altKey && event.key === "ArrowUp")) {
        event.preventDefault();
        void parentFolder(currentFolder).then((parent) => navigateTo(parent));
      } else if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
        if (!primary?.isJpeg || folderView) {
          return;
        }
        const index = jpegEntries.findIndex((entry) => entry.path === primary.path);
        const nextIndex = event.key === "ArrowRight" ? index + 1 : index - 1;
        selectJpegAt(nextIndex);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  function selectJpegAt(index: number) {
    const next = jpegEntries[index];
    if (!next) {
      return;
    }
    const item = toSelection(next);
    setSelection(selectionFromItems([item]));
    setStatus(item.name);
  }

  const selectedJpegIndex = primary
    ? jpegEntries.findIndex((entry) => entry.path === primary.path)
    : -1;
  const selectedGeoCount = selected.filter((item) =>
    geoPoints.some((point) => point.path === item.path),
  ).length;
  const treeProps = {
    rootPath: currentFolder,
    treeRoot,
    currentFolder,
    refreshKey: treeRefreshKey,
    showHidden,
    selectedPaths,
    loadChildren,
            onSelect: (item: SelectionItem, event: React.MouseEvent) => {
      void (async () => {
        if (item.isDir && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
          await navigateTo(item.path);
          return;
        }
        let ordered = entries.map(toSelection);
        if (!item.isDir) {
          const parent = parentPath(item.path);
          if (parent && parent !== currentFolder) {
            const opened = await refreshFolder(parent, true);
            ordered = opened.entries.map(toSelection);
            applySelection(viewItemForTree(item, opened.shots ?? []), event, [
              ...ordered,
              ...(opened.shots ?? []).map(toSelection),
            ], true);
            return;
          }
        }
        applySelection(viewItemForTree(item, shots), event, [
          ...ordered,
          ...shots.map(toSelection),
        ], true);
      })();
    },
            onContextSelect: (item: SelectionItem, event: React.MouseEvent) => {
      applyContextSelection(viewItemForTree(item, shots), true);
      setMenu({ x: event.clientX, y: event.clientY });
    },
    onOpenFolder: (path: string) => void navigateTo(path),
    onOpenItem: (item: SelectionItem) => void openItem(viewItemForTree(item, shots)),
            onLoadError: (message: string) => {
              setStatusKind("error");
              setStatus(message);
            },
            onDropOnFolder: (sourcePath: string, destFolder: string, copy: boolean) => {
      const sources = selectedPaths.has(sourcePath)
        ? selected.map((item) => item.path)
        : [sourcePath];
      void startTransfer(sources, destFolder, copy ? "copy" : "cut");
    },
  };

  return (
    <div className="shell">
      <AddressBar
        value={addressValue}
        showHidden={showHidden}
        onChange={setAddressValue}
        onSubmit={(value) => void navigateTo(value)}
        onReset={() => setAddressValue(currentFolder)}
        onShowHiddenChange={setShowHidden}
      />

      <div
        className="main-row"
        onContextMenu={(event) => {
          event.preventDefault();
          setMenu({ x: event.clientX, y: event.clientY });
        }}
        onClick={() => setMenu(null)}
      >
        <aside
          className="pane file-tree"
          style={{ width: paneSizes.fileTreeWidth }}
          aria-label="File tree"
        >
          <div className="pane-header">Files</div>
          <FileTree
            rootPath={currentFolder}
            treeRoot={treeRoot}
            roots={treeRoots.length > 0 ? treeRoots : undefined}
            currentFolder={currentFolder}
            refreshKey={treeRefreshKey}
            showHidden={showHidden}
            selectedPaths={selectedPaths}
            loadChildren={loadChildren}
            onSelect={treeProps.onSelect}
            onOpenFolder={treeProps.onOpenFolder}
            onOpenItem={treeProps.onOpenItem}
            onDropOnFolder={treeProps.onDropOnFolder}
          />
        </aside>

        <div
          className="splitter"
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize file tree"
          onPointerDown={(event) => onSplitterPointerDown("tree", event)}
          onPointerMove={onSplitterPointerMove}
          onPointerUp={onSplitterPointerUp}
        />

        <section
          className="pane center-pane"
          aria-label="Viewer and folder grid"
          onDragOver={(event) => {
            if (currentFolder) {
              event.preventDefault();
            }
          }}
          onDrop={(event) => {
            event.preventDefault();
            const source = event.dataTransfer.getData(AMBA_DRAG_TYPE);
            if (!source || !currentFolder) {
              return;
            }
            const sources = selectedPaths.has(source)
              ? selected.map((item) => item.path)
              : [source];
            void startTransfer(
              sources,
              currentFolder,
              event.ctrlKey || event.metaKey ? "copy" : "cut",
            );
          }}
        >
          <div className="pane-header">
            {selected.length > 1
              ? "Selection"
              : primary?.isJpeg && !folderView
                ? "Viewer"
                : primary && !primary.isDir
                  ? "File"
                  : "Folder"}
          </div>
          <div className="pane-body center-body">
            {folderView ? (
              <FolderGrid
                entries={jpegEntries}
                selectedPaths={selectedPaths}
                thumbnails={thumbnails}
                onSelect={(entry, event) => {
                  applySelection(
                    toSelection(entry),
                    event,
                    jpegEntries.map(toSelection),
                    true,
                  );
                }}
                onOpen={(entry) => void openItem(toSelection(entry))}
                onContextMenuItem={(entry, event) => {
                  applyContextSelection(toSelection(entry), true);
                  setMenu({ x: event.clientX, y: event.clientY });
                }}
              />
            ) : selected.length > 1 ? (
              <div className="placeholder-card">
                <h2>{selected.length} selected</h2>
                <p>Copy, move, or trash the current selection.</p>
              </div>
            ) : primary?.isJpeg && !folderView ? (
              <JpegViewer
                src={imageSrc}
                error={imageError}
                canGoPrevious={selectedJpegIndex > 0}
                canGoNext={selectedJpegIndex >= 0 && selectedJpegIndex < jpegEntries.length - 1}
                onPrevious={() => selectJpegAt(selectedJpegIndex - 1)}
                onNext={() => selectJpegAt(selectedJpegIndex + 1)}
              />
            ) : primary && !primary.isDir ? (
              <FileInfo
                metadata={metadata}
                fallbackName={primary.name}
                fallbackPath={primary.path}
              />
            ) : (
              <p className="placeholder">Select a JPEG to preview it.</p>
            )}
          </div>
        </section>

        <div
          className="splitter"
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize image info and map"
          onPointerDown={(event) => onSplitterPointerDown("info", event)}
          onPointerMove={onSplitterPointerMove}
          onPointerUp={onSplitterPointerUp}
        />

        <aside
          className="pane info-pane"
          style={{ width: paneSizes.infoPanelWidth }}
          aria-label="Image info and map"
        >
          <div className="info-stack">
            <div className="pane-header">Image info</div>
            <div className="pane-body info-body">
              <MetadataPanel
                metadata={metadata}
                selectionCount={selected.length}
                folderSummary={currentFolder}
                selectedGeoCount={selectedGeoCount}
                folderItemCount={entries.length}
                folderJpegCount={shotCount}
                histogram={histogram}
                histogramError={histogramError}
                histogramLoading={histogramLoading}
              />
            </div>
            <div className="pane-header">Map</div>
            <div className="pane-body map-body">
              <MapPanel
                points={geoPoints}
                selectedPath={primary?.path ?? selected[0]?.path ?? null}
                onSelectPoint={(path) => {
                  const entry = jpegEntries.find((item) => item.path === path);
                  if (entry) {
                    const item = toSelection(entry);
                    setSelection(selectionFromItems([item], true));
                    setStatus(item.name);
                    lastClickedPath.current = item.path;
                  }
                }}
              />
            </div>
          </div>
        </aside>
      </div>

      <StatusBar
        status={
          statusKind === "error" ? status : (operationsStatus(operations) ?? status)
        }
        statusKind={statusKind}
        appLabel={appLabel}
      />

      {menu ? (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          onCopy={() => {
            const paths = actionableSelection().map((item) => item.path);
            if (paths.length > 0) {
              setClipboard({ mode: "copy", paths });
            }
            setMenu(null);
          }}
          onCut={() => {
            const paths = actionableSelection().map((item) => item.path);
            if (paths.length > 0) {
              setClipboard({ mode: "cut", paths });
            }
            setMenu(null);
          }}
          onPaste={() => {
            void pasteInto(currentFolder);
            setMenu(null);
          }}
          onRename={() => {
            void beginRename();
            setMenu(null);
          }}
          onNewFolder={() => {
            void beginNewFolder();
            setMenu(null);
          }}
          onTrash={() => {
            void runTrash();
            setMenu(null);
          }}
          canSetPosition={selected.some((item) => item.isJpeg)}
          onSetPosition={() => {
            const paths = selected.filter((item) => item.isJpeg).map((item) => item.path);
            setMenu(null);
            if (paths.length === 0) {
              return;
            }
            const selectedPoint = primary
              ? geoPoints.find((point) => point.path === primary.path)
              : undefined;
            const latest = selectedPoint ?? geoPoints[geoPoints.length - 1] ?? lastPhotoPosition.current;
            void openPositionEditor(paths, currentFolder, latest).catch((err: unknown) => {
              setStatusKind("error");
              setStatus(errorMessage(err));
            });
          }}
        />
      ) : null}

      {renameValue != null && renameTarget ? (
        <RenameDialog
          value={renameValue}
          onChange={setRenameValue}
          onCommit={() => void commitRename()}
          onCancel={() => {
            setRenameValue(null);
            setRenameTarget(null);
          }}
        />
      ) : null}

      {trashTargets ? (
        <TrashDialog
          targets={trashTargets}
          onConfirm={() => void confirmTrash()}
          onCancel={() => setTrashTargets(null)}
        />
      ) : null}

      {conflictName ? (
        <ConflictDialog
          name={conflictName}
          isDir={entries.some((entry) => entry.name === conflictName && entry.isDir)}
          applyToRest={applyConflictToRest}
          onApplyToRestChange={setApplyConflictToRest}
          onChoice={(choice) => {
            setConflictName(null);
            void continueTransfer(choice);
          }}
          onCancel={() => {
            transferRef.current = null;
            setConflictName(null);
            setStatusKind("info");
            setStatus("Transfer cancelled");
          }}
        />
      ) : null}
    </div>
  );
}

export default App;
