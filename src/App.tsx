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
  listStorage,
  loadAppInfo,
  loadStartupState,
  movePaths,
  openPositionEditor,
  readClipboardFiles,
  renamePath,
  saveShellState,
  previewTrash,
  type PositionSaved,
  trashPaths,
  writeClipboardFiles,
} from "./backend";
import { readLastPhotoPosition, writeLastPhotoPosition } from "./lastPosition";
import { AddressBar } from "./components/AddressBar";
import { ConflictDialog } from "./components/ConflictDialog";
import { ContextMenu } from "./components/ContextMenu";
import { centerMode, fileTreeRoots, previewRevision, resolveRow, toSelection, treeRange } from "./session";
import { useFolderSession } from "./useFolderSession";
import { useThumbnails } from "./useThumbnails";
import { usePhotoResources } from "./usePhotoResources";
import { FileTree } from "./components/FileTree";
import { FolderGrid } from "./components/FolderGrid";
import { JpegViewer } from "./components/JpegViewer";
import { MapPanel } from "./components/MapPanel";
import { MetadataPanel } from "./components/MetadataPanel";
import { RenameDialog } from "./components/RenameDialog";
import { StatusBar } from "./components/StatusBar";
import { TrashDialog } from "./components/TrashDialog";
import { AMBA_DRAG_TYPE, parentPath } from "./format";
import { fileShortcut } from "./shortcuts";
import {
  actionableSelection as actionableSelectionItems,
  selectedItems,
  trashSelectionPaths,
  selectionAfterClick,
  selectionAfterContextMenu,
  selectionFromItems,
  type SelectionState,
} from "./selection";
import { gpsScanStatus, operationsStatus, selectionStatus } from "./status";
import {
  detectConflicts,
  fileName,
  nextUntitledName,
  transferSummary,
  transferWasSkipped,
} from "./transfer";
import type { ConflictChoice, FolderEntry, GeoPoint, SelectionItem, StorageLocation } from "./types";
import "./App.css";

const MIN_PANE_WIDTH = 140;
const MIN_CENTER_WIDTH = 220;
const SPLITTER_WIDTH = 5;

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

function App() {
  const [ready, setReady] = useState(false);
  const [appLabel, setAppLabel] = useState("Amba");
  const [homeFolder, setHomeFolder] = useState("");
  const [storage, setStorage] = useState<StorageLocation[]>([]);
  const [filesystemRoots, setFilesystemRoots] = useState<string[]>([]);
  const [networkRoots, setNetworkRoots] = useState<string[]>([]);
  const [networkLoading, setNetworkLoading] = useState(false);
  const [status, setStatus] = useState("Starting…");
  const [statusKind, setStatusKind] = useState<"info" | "error">("info");
  const [operations, setOperations] = useState<Record<string, string>>({
    startup: "starting",
  });
  const [paneSizes, setPaneSizes] = useState<PaneSizes>(DEFAULT_PANE_SIZES);
  const [points, setPoints] = useState<{ folder: string; items: GeoPoint[] }>({
    folder: "",
    items: [],
  });
  const clipboard = useRef<ClipboardState>(null);
  const clipboardWrite = useRef(Promise.resolve());
  const [renameValue, setRenameValue] = useState<string | null>(null);
  const [renameTarget, setRenameTarget] = useState<SelectionItem | null>(null);
  const [conflictName, setConflictName] = useState<string | null>(null);
  const [applyConflictToRest, setApplyConflictToRest] = useState(false);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [trashTargets, setTrashTargets] = useState<{
    paths: string[];
    confirmed: string[];
  } | null>(null);
  const lastPhotoPosition = useRef(readLastPhotoPosition());
  const paneSizesRef = useRef(paneSizes);
  const dragRef = useRef<{
    pane: "tree" | "info";
    startX: number;
    startTree: number;
    startInfo: number;
  } | null>(null);
  const transferRef = useRef<TransferState | null>(null);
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
  const notify = useCallback((message: string, error = false) => {
    setStatusKind(error ? "error" : "info");
    setStatus(message);
  }, []);
  const onSaved = useCallback((saved: PositionSaved) => {
    const { folder, latitude, longitude } = saved;
    if (latitude == null || longitude == null) return;
    const changed = new Set(saved.paths);
    setPoints((current) => ({
      folder,
      items: [
        ...(current.folder === folder
          ? current.items.filter((p) => !changed.has(p.path))
          : []),
        ...saved.paths.map((path) => ({ path, name: fileName(path), latitude, longitude })),
      ],
    }));
  }, []);
  const {
    session,
    dispatch,
    navigateTo,
    refreshFolder,
    addressValue,
    setAddressValue,
    goUp,
    setShowHidden,
    requestedHidden,
  } = useFolderSession(setOperation, notify, onSaved);
  const {
    folder: { entries, shots, shotCount, path: currentFolder },
    selection,
    showHidden,
    index,
    revision: treeRefreshKey,
  } = session;
  const selected = selectedItems(selection);
  const primary = selected.length === 1 ? selected[0] : null;
  const folderView = centerMode(selection) === "grid";
  const jpegEntries = shots;
  const geoPoints = useMemo(
    () =>
      points.folder === currentFolder
        ? points.items.filter((point) => index.cards.has(point.path))
        : [],
    [currentFolder, index, points],
  );
  const selectedPaths = useMemo(() => new Set(selected.map((item) => item.path)), [selected]);
  const {
    details,
    histogram: chart,
    image,
  } = usePhotoResources(
    currentFolder,
    treeRefreshKey,
    index,
    selected,
    session.focus,
    !folderView,
    setOperation,
  );
  const metadata = details.data;
  const previewKeys = useMemo(
    () => new Map(shots.map((e) => [e.path, previewRevision(e, index)])),
    [index, shots],
  );
  const [visibleShots, setVisibleShots] = useState<FolderEntry[]>([]);
  const portable = currentFolder.startsWith("device://");
  const thumbnails = useThumbnails(
    portable ? visibleShots : jpegEntries, previewKeys, folderView, setOperation,
  );
  paneSizesRef.current = paneSizes;

  function setSelection(next: SelectionState, focus?: string | null, anchor?: string | null) {
    dispatch({ type: "select", selection: next, focus, anchor });
    notify("");
  }

  const treeRoots = fileTreeRoots(filesystemRoots, networkRoots, currentFolder, homeFolder, storage);
  const rootPaths = new Set(treeRoots.map((root) => root.path));
  const refreshStorage = useCallback(() => {
    void listStorage().then(setStorage).catch((err) => notify(errorMessage(err), true));
  }, [notify]);

  const refreshNetwork = useCallback(async () => {
    setNetworkLoading(true);
    try {
      // Show mounted servers while the operating system discovers the others.
      const mounted = await listNetwork(true);
      setNetworkRoots((previous) => previous.length ? previous : mounted);
      setNetworkRoots(await listNetwork());
    } catch (err) {
      notify(errorMessage(err), true);
    } finally {
      setNetworkLoading(false);
    }
  }, [notify]);

  useEffect(() => {
    if (ready && desktopAvailable()) {
      refreshStorage();
      void refreshNetwork();
    }
  }, [ready, refreshNetwork, refreshStorage]);

  function refreshTree() {
    // A folder refresh also reloads the expanded branches through treeRefreshKey.
    if (currentFolder) void refreshFolder(currentFolder);
    refreshStorage();
    void listRoots().then(setFilesystemRoots).catch((err) => notify(errorMessage(err), true));
    if (!networkLoading) void refreshNetwork();
  }

  const persistState = useCallback(async () => {
    if (!currentFolder || !desktopAvailable()) {
      return;
    }
    try {
      await saveShellState(currentFolder, paneSizesRef.current);
    } catch (err: unknown) {
      setStatusKind("error");
      setStatus(`Could not save layout: ${errorMessage(err)}`);
    }
  }, [currentFolder]);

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
        const [info, startup, roots] = await Promise.all([
          loadAppInfo(),
          loadStartupState(),
          listRoots(),
        ]);
        if (cancelled) {
          return;
        }
        setAppLabel(`${info.name} ${info.version}`);
        setHomeFolder(startup.homeFolder);
        setFilesystemRoots(roots);
        setPaneSizes(clampPaneSizes(startup.paneSizes, window.innerWidth));
        await navigateTo(
          startup.currentFolder,
          startup.selectedPath ? { path: startup.selectedPath, mode: "inspect" } : undefined,
          startup.showHidden,
        );
        if (startup.launchError) {
          notify(startup.launchError, true);
        } else if (startup.lastFolderMissing) {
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
      setOperation("gps", gpsScanStatus(currentFolder));
      try {
        const points = await folderGeoPoints(currentFolder, showHidden);
        if (!cancelled) {
          setPoints({ folder: currentFolder, items: points });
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
  }, [currentFolder, treeRefreshKey, setOperation, showHidden]);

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

  const loadChildren = useCallback(
    (path: string) =>
      path === currentFolder ? Promise.resolve(entries) : listDir(path, showHidden),
    [currentFolder, entries, showHidden],
  );

  function applySelection(
    item: SelectionItem,
    event: React.MouseEvent,
    ordered: SelectionItem[],
    focus = item.path,
  ) {
    const next = selectionAfterClick({
      item,
      current: selection,
      ordered,
      modifiers: event,
      lastClickedPath: session.anchor
        ? (index.cards.get(session.anchor)?.path ?? session.anchor)
        : null,
      stayInFolder: true,
    });
    setSelection(next.selection, focus, event.shiftKey ? next.lastClickedPath : focus);
  }

  function applyContextSelection(item: SelectionItem, focus = item.path) {
    const next = selectionAfterContextMenu({ item, current: selection, stayInFolder: true });
    if (next !== selection || session.focus !== focus) setSelection(next, focus);
  }

  async function openItem(item: SelectionItem) {
    if (item.isDir) {
      await navigateTo(item.path);
      return;
    }
    const parent = parentPath(item.path);
    if (parent && parent !== currentFolder) {
      await navigateTo(parent, { path: item.path, mode: "open" });
      return;
    }
    const card = resolveRow(item, index);
    setSelection(selectionFromItems([card]), item.path);
  }

  function editPosition() {
    if (portable) return notify("Portable devices are read-only");
    const paths = selected.filter((item) => item.isJpeg).map((item) => item.path);
    if (!paths.length) return;
    const point =
      geoPoints.find((p) => p.path === primary?.path) ??
      geoPoints[geoPoints.length - 1] ??
      lastPhotoPosition.current;
    void openPositionEditor(paths, currentFolder, showHidden, point).catch((err) =>
      notify(errorMessage(err), true),
    );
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
    if (state.mode === "cut" && clipboard.current?.mode === "cut") {
      clipboard.current = null;
    }
    await refreshFolder(currentFolder, true);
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
      try {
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
    if (destDir.startsWith("device://") || sources.some((p) => p.startsWith("device://"))) {
      return notify("Portable devices are read-only");
    }
    if (sources.some((p) => rootPaths.has(p))) return;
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

  function copySelection(mode: "copy" | "cut") {
    const paths = actionableSelection().map((item) => item.path);
    if (!paths.length) return;
    const selection = { mode, paths };
    clipboard.current = selection;
    const items = paths.length === 1 ? "1 item" : `${paths.length} items`;
    notify(`${items} ready to ${mode === "copy" ? "copy" : "move"}`);
    if (mode === "cut") return;

    // Serialize writes so a quick second copy or paste cannot race the first one.
    clipboardWrite.current = clipboardWrite.current.then(async () => {
      if (clipboard.current !== selection) return;
      try {
        await writeClipboardFiles(paths);
        if (clipboard.current === selection) clipboard.current = null;
      } catch {
        if (clipboard.current === selection) notify(`${items} ready to copy within Amba only`);
      }
    });
  }

  async function pasteInto(destDir: string) {
    if (!destDir || transferRef.current) return;
    try {
      await clipboardWrite.current;
      const local = clipboard.current;
      const paths = local?.paths ?? (await readClipboardFiles());
      if (!paths.length) {
        notify("No files on the clipboard");
        return;
      }
      await startTransfer(paths, destDir, local?.mode ?? "copy");
    } catch (err) {
      notify(errorMessage(err), true);
    }
  }

  function actionableSelection(items: SelectionItem[] = selected): SelectionItem[] {
    return actionableSelectionItems(items, currentFolder).filter(
      (item) => !rootPaths.has(item.path) && !item.path.startsWith("device://"),
    );
  }

  const trashRequest = useRef(0);
  const selectionKey = JSON.stringify(selected.map((item) => item.path));
  useEffect(() => {
    trashRequest.current++;
    setTrashTargets(null);
  }, [currentFolder, selectionKey]);

  async function runTrash() {
    const id = ++trashRequest.current;
    const paths = trashSelectionPaths(actionableSelection(), currentFolder);
    if (!paths.length) return;
    try {
      const confirmed = await previewTrash(paths);
      if (id !== trashRequest.current) return;
      if (confirmed.length && !confirmed.includes(currentFolder))
        setTrashTargets({ paths, confirmed });
    } catch (err) {
      if (id === trashRequest.current) notify(errorMessage(err), true);
    }
  }

  async function confirmTrash() {
    if (!trashTargets) return;
    const { paths, confirmed } = trashTargets;
    setTrashTargets(null);
    try {
      const result = await trashPaths(paths, confirmed);
      notify(result.partialFailure ?? result.message, Boolean(result.partialFailure));
      await refreshFolder(currentFolder, false);
    } catch (err) {
      notify(errorMessage(err), true);
      await refreshFolder(currentFolder);
    }
  }

  async function beginRename(item: SelectionItem | null = primary) {
    if (!item || !actionableSelection([item]).length) {
      return;
    }
    setRenameTarget(item);
    setRenameValue(index.files.get(item.path)?.name ?? item.name);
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
      if (wasPrimary && opened) {
        const file = opened.entries.find((entry) => entry.name === nextName);
        const renamed = opened.shots.find((entry) => entry.path === file?.path) ?? file;
        if (renamed) {
          dispatch({
            type: "select",
            selection: selectionFromItems([toSelection(renamed)], stayInFolder),
          });
        }
      }
    } catch (err: unknown) {
      setStatusKind("error");
      setStatus(errorMessage(err));
    }
  }

  async function beginNewFolder() {
    if (portable) return notify("Portable devices are read-only");
    try {
      const listing = await listDir(currentFolder, true);
      const name = nextUntitledName(listing.map((entry) => entry.name));
      const result = await createFolder(currentFolder, name);
      setStatus(result.message);
      const opened = await refreshFolder(currentFolder, true);
      const created = opened?.entries.find((entry) => entry.name === name);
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
      if (
        event.defaultPrevented ||
        event.isComposing ||
        typingTarget ||
        target?.isContentEditable
      ) {
        return;
      }
      const dialogOpen = renameValue != null || conflictName != null || trashTargets != null;
      if (event.key === "Escape") {
        setMenu(null);
        trashRequest.current++;
        setTrashTargets(null);
        if (!event.repeat && !folderView && !menu && !dialogOpen) {
          event.preventDefault();
          setSelection(selectionFromItems(selected, true), session.focus, session.anchor);
        }
        return;
      }
      if (dialogOpen) {
        return;
      }
      const action = fileShortcut(
        event,
        selected.length > 0 && navigator.platform.startsWith("Mac"),
      );
      if (action) {
        if (action === "copy" && window.getSelection()?.toString()) return;
        event.preventDefault();
        if (event.repeat) return;
        setMenu(null);
        if (action === "trash") void runTrash();
        else if (action === "paste") void pasteInto(currentFolder);
        else copySelection(action);
        return;
      }
      if (menu) return;
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      if (key === "h" && mod) {
        event.preventDefault();
        setShowHidden(!requestedHidden);
      } else if (key === "a" && mod) {
        event.preventDefault();
        const items = jpegEntries.map(toSelection);
        setSelection(selectionFromItems(items, true));
      } else if (event.key === "F2") {
        void beginRename();
      } else if (key === "p" && mod && event.shiftKey) {
        event.preventDefault();
        editPosition();
      } else if (event.key === "Enter" && primary) {
        if (target?.closest("button") && !target.closest(".tree-label, .thumb-card")) return;
        event.preventDefault();
        const focused =
          session.focus && index.cards.get(session.focus)?.path === primary.path
            ? index.files.get(session.focus)
            : null;
        void openItem(focused ?? primary);
      } else if (event.key === "Backspace" || (event.altKey && event.key === "ArrowUp")) {
        event.preventDefault();
        void goUp();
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
  }

  const selectedJpegIndex = primary
    ? jpegEntries.findIndex((entry) => entry.path === primary.path)
    : -1;
  const selectedGeoCount = selected.filter((item) =>
    geoPoints.some((point) => point.path === item.path),
  ).length;
  const treePaths = new Set(selectedPaths);
  if (session.focus) {
    const card = index.cards.get(session.focus);
    if (card && treePaths.delete(card.path)) treePaths.add(session.focus);
  }

  async function selectTreeRow(
    row: SelectionItem,
    event: React.MouseEvent,
    rows: SelectionItem[],
    context = false,
  ) {
    const plain = !event.ctrlKey && !event.metaKey && !event.shiftKey;
    if (row.isDir && plain && !context) {
      await navigateTo(row.path);
      return;
    }
    const parent = parentPath(row.path);
    if (!row.isDir && parent && parent !== currentFolder) {
      const opened = await navigateTo(parent, { path: row.path, mode: "inspect" });
      if (!opened?.entries.some((entry) => entry.path === row.path)) return;
    } else {
      const item = resolveRow(row, index);
      if (context) {
        applyContextSelection(item, row.path);
      } else {
        const range = event.shiftKey ? treeRange(rows, session.anchor, row.path, index) : null;
        if (range) setSelection(selectionFromItems(range, true), row.path, session.anchor);
        else applySelection(item, event, [], row.path);
      }
    }
    if (context) setMenu({ x: event.clientX, y: event.clientY });
  }

  function drop(source: string, destination: string, copy: boolean) {
    const path = index.cards.get(source)?.path ?? source;
    const sources = actionableSelectionItems<{ path: string }>(
      selectedPaths.has(path) ? selected : [{ path }],
      currentFolder,
    ).map((item) => item.path);
    if (sources.length) void startTransfer(sources, destination, copy ? "copy" : "cut");
  }

  return (
    <div className="shell">
      <AddressBar
        value={addressValue}
        showHidden={requestedHidden}
        onChange={setAddressValue}
        onSubmit={async (value) => Boolean(await navigateTo(value))}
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
          <div className="pane-header files-header">
            Files
            <button
              type="button"
              disabled={!ready}
              onClick={refreshTree}
              aria-label="Refresh file tree"
              title="Refresh drives, folders and network computers"
            >
              Refresh
            </button>
          </div>
          <FileTree
            roots={treeRoots}
            currentFolder={currentFolder}
            refreshKey={treeRefreshKey}
            showHidden={showHidden}
            selectedPaths={treePaths}
            loadChildren={loadChildren}
            onSelect={(item, event, rows) => void selectTreeRow(item, event, rows)}
            onContextSelect={(item, event) => void selectTreeRow(item, event, [], true)}
            onOpenFolder={(path) => void navigateTo(path)}
            onOpenItem={(item) => void openItem(item)}
            onLoadError={(message) => notify(message, true)}
            onDropOnFolder={drop}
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
            drop(source, currentFolder, event.ctrlKey || event.metaKey);
          }}
        >
          <div className="pane-header">
            {folderView ? (selected.length > 1 ? "Selection" : "Folder") : "Viewer"}
            {!folderView && primary && (
              <span className="viewer-filename">
                {portable ? primary.name : fileName(index.cards.get(primary.path)?.displayPath ?? primary.path)}
              </span>
            )}
            {portable && <span>Read-only</span>}
          </div>
          <div className="pane-body center-body">
            {folderView ? (
              <FolderGrid
                entries={jpegEntries}
                onVisible={portable ? setVisibleShots : undefined}
                selectedPaths={selectedPaths}
                thumbnails={thumbnails}
                previewKeys={previewKeys}
                onSelect={(entry, event) => {
                  applySelection(toSelection(entry), event, jpegEntries.map(toSelection));
                }}
                onOpen={(entry) => void openItem(toSelection(entry))}
                onContextMenuItem={(entry, event) => {
                  applyContextSelection(toSelection(entry));
                  setMenu({ x: event.clientX, y: event.clientY });
                }}
              />
            ) : (
              <JpegViewer
                src={image.data}
                error={image.error}
                canGoPrevious={selectedJpegIndex > 0}
                canGoNext={
                  selectedJpegIndex >= 0 && selectedJpegIndex < jpegEntries.length - 1
                }
                onPrevious={() => selectJpegAt(selectedJpegIndex - 1)}
                onNext={() => selectJpegAt(selectedJpegIndex + 1)}
              />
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
                folderSummary={
                  details.error ?? (details.loading ? "Reading metadata…" : currentFolder)
                }
                selectedGeoCount={selectedGeoCount}
                folderItemCount={entries.length}
                folderJpegCount={shotCount}
                histogram={chart.data}
                histogramError={chart.error}
                histogramLoading={chart.loading}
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
                  }
                }}
              />
            </div>
          </div>
        </aside>
      </div>

      <StatusBar
        status={
          statusKind === "error"
            ? status
            : (operationsStatus(operations) ??
              (status ||
                selectionStatus({ selection, entries, jpegEntries, metadata, shotCount })))
        }
        statusKind={statusKind}
        appLabel={appLabel}
      />

      {menu ? (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          readOnly={portable}
          protectedSelection={selected.some((item) => rootPaths.has(item.path) || item.path.startsWith("device://"))}
          onCopy={() => {
            copySelection("copy");
            setMenu(null);
          }}
          onCut={() => {
            copySelection("cut");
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
          canSetPosition={!portable && selected.some((item) => item.isJpeg)}
          onSetPosition={() => {
            setMenu(null);
            editPosition();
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
          targets={trashTargets.confirmed}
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
