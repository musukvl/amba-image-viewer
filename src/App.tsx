import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { desktopAvailable, errorMessage, loadAppInfo, loadShellSettings, resolveStartupFolder,
  openAiChat, openDefault, openFolder, openInFileManager, openPositionEditor, openWith, renderJpg, setJpegRating } from "./backend";
import { usePaneLayout, clampPaneSizes } from "./usePaneLayout";
import { useFolderMap, useMapScan } from "./useFolderMap";
import { actionsFor, canOpenInFileManager, oneDriveRoot } from "./storage";
import { fileName } from "./transfer";
import { useLocations } from "./useLocations";
import { useFileActions } from "./useFileActions";
import { AddressBar } from "./components/AddressBar";
import { ConflictDialog } from "./components/ConflictDialog";
import { ContextMenu } from "./components/ContextMenu";
import {
  aiChatTarget, centerMode, openWithTarget, previewFile, previewRevision,
  indexFolder, resolveRow, selectionForOpen, toSelection, treeRange, type SelectionScope,
} from "./session";
import { selectionTargets } from "./selectionTargets";
import { useFolderSession } from "./useFolderSession";
import type { ThumbnailViewport } from "./thumbnailQueue";
import { useThumbnails } from "./useThumbnails";
import { usePhotoResources } from "./usePhotoResources";
import { FileTree, useTreeView } from "./components/FileTree";
import { FileName } from "./components/FileName";
import { DEFAULT_GRID_ZOOM, FolderGrid } from "./components/FolderGrid";
import { GalleryControls, GalleryFilters } from "./components/GalleryControls";
import { useGallery } from "./useGallery";
import { noFilter } from "./gallery";
import { ImageViewer } from "./components/ImageViewer";
import { MapPanel } from "./components/MapPanel";
import { MetadataPanel } from "./components/MetadataPanel";
import { RenameDialog } from "./components/RenameDialog";
import { StatusBar } from "./components/StatusBar";
import { ResultsDialog, type OperationReport } from "./components/OperationResults";
import { DeleteDialog } from "./components/DeleteDialog";
import { AMBA_DRAG_TYPE, formatPath, parentPath } from "./format";
import { fileShortcut } from "./shortcuts";
import {
  actionablePaths, commandPath, isViewable, textFormat,
  selectedItems,
  selectionAfterClick,
  selectionAfterContextMenu,
  selectionFromItems,
  type SelectionState,
} from "./selection";
import { operationsStatus, selectionStatus } from "./status";
import type { RenameTarget, SelectionItem } from "./types";
import "./App.css";

const TextViewer = lazy(() => import("./components/TextViewer"));

type MenuTarget = {
  x: number; y: number;
  target: Pick<SelectionItem, "path" | "isDir">;
  rename?: RenameTarget;
  background?: boolean;
  canPaste?: boolean;
};

function App() {
  const [ready, setReady] = useState(false);
  const [appLabel, setAppLabel] = useState("Amba");
  const [homeFolder, setHomeFolder] = useState(window.amba?.home ?? "");
  const [status, setStatus] = useState("Starting…");
  const [statusKind, setStatusKind] = useState<"info" | "error">("info");
  const [operations, setOperations] = useState<Record<string, string>>({});
  const [menu, setMenu] = useState<MenuTarget | null>(null);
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
  const { points, setPoints, onSaved } = useFolderMap();
  const {
    session,
    dispatch,
    navigateTo,
    refreshFolder,
    captureDestination,
    addressValue,
    submitAddress,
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
  const scanGps = useMapScan(session.folder, showHidden, setPoints, setOperation, notify);
  const { treeRoots, rootPaths, networkStatus, discoveryRevision, refreshTree } =
    useLocations(currentFolder, homeFolder, refreshFolder, notify);
  const { paneSizes, setPaneSizes, splitterProps } =
    usePaneLayout(ready, session.folder.location?.displayPath ?? currentFolder, notify);
  const [treeView, setTreeView] = useTreeView();
  const targets = useMemo(
    () => selectionTargets(selection, index, session.focus, currentFolder),
    [selection, index, session.focus, currentFolder],
  );
  const { selected, primary, preview, textFile, treePaths, cardPaths: selectedPaths } = targets;
  const folderView = centerMode(selection) === "grid";
  const [editPath, setEditPath] = useState<string>();
  const viewerPath = folderView ? undefined : preview?.path;
  useEffect(() => {
    if (editPath && editPath !== viewerPath) setEditPath(undefined);
  }, [editPath, viewerPath]);
  const geoPoints = useMemo(
    () =>
      points.snapshot === session.folder
        ? points.items.filter((point) => index.cards.has(point.path))
        : session.folder.geo?.points ?? [],
    [session.folder, index, points],
  );
  const {
    details,
    histogram: chart,
    image, text,
  } = usePhotoResources(
    currentFolder,
    treeRefreshKey,
    index,
    targets,
    !folderView,
    setOperation,
  );
  const metadata = details.data;
  // A RAW card may report JPEG metadata from its preview. Only edit a physical JPEG.
  const infoFile = metadata && index.files.get(metadata.path);
  const previewKeys = useMemo(
    () => new Map(shots.map((e) => [e.path, previewRevision(e, index)])),
    [index, shots],
  );
  const [gridZoom, setGridZoom] = useState(DEFAULT_GRID_ZOOM);
  useEffect(() => setGridZoom(DEFAULT_GRID_ZOOM), [currentFolder]);
  const [viewport, setViewport] = useState<ThumbnailViewport>({ entries: [], visibleCount: 0 });
  const gallery = useGallery(
    currentFolder, shots, index, viewport.entries, folderView, geoPoints,
    points.snapshot === session.folder ? points.scan : "pending",
  );
  const imageEntries = gallery.entries;
  const matches = useMemo(() => new Set(imageEntries.map(item => item.path)), [imageEntries]);
  // A fresh index temporarily has no ratings. Keep the selection until the
  // scan settles, but never let a command act on a hidden or unverified item.
  const selectionBlocked = gallery.active && folderView &&
    selected.some(item => index.cards.has(item.path) && !matches.has(item.path));
  useEffect(() => {
    if (!selectionBlocked || gallery.loading) return;
    const remaining = selected.filter(item => !index.cards.has(item.path) || matches.has(item.path));
    if (remaining.length !== selected.length) {
      dispatch({ type: "select", selection: selectionFromItems(remaining, true) });
    }
  }, [dispatch, selectionBlocked, gallery.loading, index, matches, selected]);
  const readOnly = !session.folder.location?.capabilities.create;
  const thumbnails = useThumbnails(
    viewport, previewKeys, folderView, setOperation,
  );
  // Folder watches rebuild selection objects even when the user hasn't moved.
  const selectionVersion = useRef(0);
  function setSelection(next: SelectionState, focus?: string | null, anchor?: string | null) {
    selectionVersion.current++;
    dispatch({ type: "select", selection: next, focus, anchor });
    notify("");
  }

  useEffect(() => {
    let cancelled = false;
    const stillAtStartup = captureDestination("");
    async function boot() {
      if (!desktopAvailable()) {
        setStatusKind("error");
        setStatus("Desktop backend unavailable");
        setReady(true);
        return;
      }
      void loadAppInfo().then(info => {
        if (!cancelled) setAppLabel(`${info.name} ${info.version}`);
      }).catch(err => console.warn("Could not load app version", err));
      try {
        const settings = await loadShellSettings();
        if (cancelled) return;
        setPaneSizes(clampPaneSizes(settings.paneSizes, window.innerWidth));
        setReady(true);
        const startup = await resolveStartupFolder(settings);
        // A slow restore must not replace a folder the user already chose.
        if (cancelled || !stillAtStartup()) return;
        setHomeFolder(startup.homeFolder);
        const opened = await navigateTo(
          startup.currentFolder,
          startup.selectedPath ? { path: startup.selectedPath, mode: "launch", scope: "row" } : undefined,
          // A hidden launch target must be visible even when the preference is off.
          startup.showHidden || undefined,
        );
        if (cancelled || !opened) return;
        if (startup.launchError) {
          notify(startup.launchError, true);
        } else if (startup.lastFolderMissing) {
          setStatus("Last folder is unavailable; opened home folder");
        }
      } catch (err: unknown) {
        if (!cancelled && stillAtStartup()) notify(errorMessage(err), true);
        if (!cancelled) setReady(true);
      }
    }
    void boot();
    return () => {
      cancelled = true;
    };
    // Boot once.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const treeHidden = currentFolder ? showHidden : requestedHidden;
  const loadChildren = useCallback(
    (path: string) =>
      path === currentFolder ? Promise.resolve(session.folder) : openFolder(path, treeHidden),
    [currentFolder, session.folder, treeHidden],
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
      stayInFolder: folderView,
    });
    const remaining = selectedItems(next.selection);
    if (remaining.length < selected.length && !remaining.some(entry => commandPath(entry) === commandPath(item))) {
      const last = remaining[remaining.length - 1];
      setSelection(next.selection, last ? commandPath(last) : null);
      return;
    }
    setSelection(next.selection, focus, event.shiftKey ? next.lastClickedPath : focus);
  }

  function applyContextSelection(item: SelectionItem, focus = item.path) {
    const next = selectionAfterContextMenu({ item, current: selection, stayInFolder: true });
    if (selectedItems(next).length === 1) {
      setSelection(selectionFromItems([item], folderView), focus);
    } else if (next !== selection || session.focus !== focus) setSelection(next, focus);
  }

  async function openItem(item: SelectionItem, scope: SelectionScope) {
    if (item.isDir) {
      await navigateTo(item.path);
      return;
    }
    const parent = parentPath(item.path);
    if (parent && parent !== currentFolder) {
      await navigateTo(parent, { path: item.path, mode: "open", scope });
      return;
    }
    const card = selectionForOpen(item, index, scope);
    if (index.cards.has(card.path) && !matches.has(card.path)) gallery.setFilter(noFilter);
    setSelection(selectionFromItems([card]), item.path);
  }

  function editPosition() {
    if (!canSetPosition) return;
    const point = primary && metadata?.path === primary.path &&
      metadata.latitude != null && metadata.longitude != null
      ? { path: primary.path, name: primary.name, latitude: metadata.latitude, longitude: metadata.longitude }
      : null;
    void openPositionEditor(targets.positionPaths, currentFolder, showHidden, point).catch((err) =>
      notify(errorMessage(err), true),
    );
  }

  const [reports, setReports] = useState<OperationReport[]>([]);
  const [resultsOpen, setResultsOpen] = useState(false);
  function showFailure(report: OperationReport) {
    setReports(current => [report, ...current]);
    setResultsOpen(true);
  }

  const { canSetPosition, canTransfer, canCut, canDelete, copySelection, canPasteInto, pasteInto, startTransfer, conflictDialog, folderMove, beginRename, defaultRename, canRename,
    renameTarget, setRenameTarget, commitRename, beginNewFolder, deleteRequest, deleteTargets, setDeleteTargets, runDelete, confirmDelete } = useFileActions(
    { session, navigateTo, refreshFolder, captureDestination }, targets, treeView, rootPaths, notify, setSelection, selectionBlocked, showFailure,
  );
  const menuTarget = menu?.target;
  const menuFolder = menuTarget?.isDir ? menuTarget.path : undefined;
  const writableFolder = !!menuFolder && actionsFor(menuFolder, index.location, index, rootPaths).create;
  const menuRename = menu && (menu.background || primary) ? menu.rename ?? defaultRename() : null;
  const treeFile = menu?.rename?.kind === "file" ? menu.rename.path : undefined;
  const filePath = treeFile ?? textFile?.path;
  const openFile = menu || textFile ? openWithTarget(primary, filePath, index) : null;
  const menuFile = menu && !menuFolder && !selectionBlocked ? openFile : null;
  const editable = !readOnly && menuFile && !textFormat(menuFile.name)
    && (menuFile.isArw || isViewable(menuFile)) && targets.card;
  const chatTarget = menu?.background
    ? writableFolder ? { folder: menu.target.path, files: [] } : null
    : menu && !selectionBlocked ? aiChatTarget(selected, filePath, index) : null;
  const positionAvailable = !menuFolder && canSetPosition && targets.positionPaths.length === selected.length
    && selected.every(item => !textFormat(commandPath(item)));

  function showMenu(next: MenuTarget) {
    setMenu(next);
    if (next.target.isDir) {
      void canPasteInto(next.target.path).then(available => {
        if (available) setMenu(current => current === next ? { ...current, canPaste: true } : current);
      }).catch(() => { /* An unreadable clipboard has no paste action. */ });
    }
  }

  function menuAction(available: boolean, action: () => void) {
    if (!available) return undefined;
    return () => {
      setMenu(null);
      action();
    };
  }

  function openMenuFile(open: (path: string) => Promise<void>) {
    setMenu(null);
    if (menuFile) void open(menuFile.path).catch((err) => notify(errorMessage(err), true));
  }

  async function saveRating(rating: number) {
    if (!metadata) return;
    notify("");
    setOperation("rating", "Saving rating…");
    try {
      await setJpegRating(metadata.path, rating);
      await refreshFolder(currentFolder);
    } catch (err) {
      notify(`Could not save rating for ${metadata.name}. ${errorMessage(err)}`, true);
    } finally {
      setOperation("rating", null);
    }
  }

  async function showExport(name: string, path: string) {
    if (gallery.active && !matches.has(path)) gallery.setFilter(noFilter);
    const folder = await navigateTo(currentFolder, { path, mode: "open", scope: "row" });
    if (!folder) return;
    if (folder.entries.some(entry => entry.path === path)) notify(`Saved ${name}`);
    else notify(`Saved ${name}, but could not open it.`, true);
  }

  async function renderSettings(path: string) {
    const stillHere = captureDestination(currentFolder);
    const version = selectionVersion.current;
    setOperation("render", "Rendering JPG…");
    try {
      const saved = await renderJpg(path);
      if (!saved || !stillHere()) return;
      const folder = await refreshFolder(currentFolder);
      if (!folder || !stillHere()) return;
      // Recheck after the asynchronous listing too. Opening the result
      // unmounts the current viewer and would discard an active Edit draft.
      if (version === selectionVersion.current) {
        const row = folder.entries.find(entry => entry.path === saved.exportedPath);
        if (!row) return notify(`Saved ${saved.exported}, but could not open it.`, true);
        if (gallery.active && !matches.has(row.path)) gallery.setFilter(noFilter);
        const card = selectionForOpen(row, indexFolder(folder), "row");
        setSelection(selectionFromItems([card]), row.path);
      }
      notify(`Saved ${saved.exported}`);
    } finally {
      setOperation("render", null);
    }
  }

  useLayoutEffect(() => {
    function onKey(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      const typingTarget =
        target &&
        (target.tagName === "TEXTAREA" ||
          (target.tagName === "INPUT" && (target as HTMLInputElement).type !== "checkbox"));
      if (
        event.defaultPrevented ||
        target?.closest(".crop-dialog") ||
        event.isComposing ||
        typingTarget ||
        target?.isContentEditable
      ) {
        return;
      }
      const dialogOpen = resultsOpen || renameTarget != null || conflictDialog != null || deleteTargets != null;
      if (event.key === "Escape") {
        setMenu(null);
        deleteRequest.current++;
        setDeleteTargets(null);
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
        if (action === "paste") void pasteInto(menuFolder ?? currentFolder);
        else if (menu?.background) return;
        else if (action === "delete") void runDelete();
        else copySelection(action);
        return;
      }
      if (menu) return;
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      if (key === "h" && mod) {
        event.preventDefault();
        if (ready && !event.repeat) setShowHidden(!requestedHidden);
      } else if (key === "a" && mod) {
        event.preventDefault();
        const items = imageEntries.map(toSelection);
        setSelection(selectionFromItems(items, true));
      } else if (event.key === "F2") {
        event.preventDefault();
        if (!event.repeat) beginRename();
      } else if (key === "p" && mod && event.shiftKey) {
        event.preventDefault();
        editPosition();
      } else if (event.key === "Enter" && primary) {
        if (target?.closest("a[href]")) return;
        if (target?.closest("button") && !target.closest(".thumb-card")) return;
        event.preventDefault();
        const focused =
          session.focus && index.cards.get(session.focus)?.path === primary.path
            ? index.files.get(session.focus)
            : null;
        void openItem(focused ?? primary, primary.rowPath ? "row" : "card");
      } else if (event.key === "Backspace" || (event.altKey && event.key === "ArrowUp")) {
        event.preventDefault();
        void goUp();
      } else if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
        if (!primary || folderView || textFile) {
          return;
        }
        const index = imageEntries.findIndex((entry) => entry.path === primary.path);
        const nextIndex = event.key === "ArrowRight" ? index + 1 : index - 1;
        selectImageAt(nextIndex);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  function selectImageAt(position: number) {
    const next = imageEntries[position];
    if (!next) {
      return;
    }
    const item = toSelection(next);
    setSelection(selectionFromItems([item]), previewFile(next, index).path);
  }

  const selectedImageIndex = primary
    ? imageEntries.findIndex((entry) => entry.path === primary.path)
    : -1;
  const selectedGeoCount = selected.filter((item) =>
    geoPoints.some((point) => point.path === item.path),
  ).length;

  async function selectTreeRow(
    row: SelectionItem,
    event: React.MouseEvent,
    rows: SelectionItem[],
    context?: RenameTarget,
  ) {
    const plain = !event.ctrlKey && !event.metaKey && !event.shiftKey;
    if (row.isDir && plain && !context) {
      await navigateTo(row.path);
      return;
    }
    const parent = parentPath(row.path);
    if (!row.isDir && parent && parent !== currentFolder) {
      const opened = await navigateTo(parent, {
        path: row.path,
        mode: folderView || !plain || context ? "inspect" : "open",
        scope: context?.kind === "shot" ? "card" : "row",
      });
      if (!opened?.entries.some((entry) => entry.path === row.path)) return;
    } else {
      const item = context?.kind === "shot" ? selectionForOpen(row, index, "card") : resolveRow(row, index);
      if (gallery.active && (!matches.has(item.path) || event.shiftKey)) gallery.setFilter(noFilter);
      if (context) {
        applyContextSelection(item, row.path);
      } else {
        const range = event.shiftKey ? treeRange(rows, session.anchor, row.path, index) : null;
        if (range) setSelection(selectionFromItems(range, true), row.path, session.anchor);
        else applySelection(item, event, [], row.path);
      }
    }
    if (context) {
      const rename = context.kind === "folder" && !folderView && preview
        ? { ...context, viewerPath: preview.path }
        : context;
      const target = context.kind === "shot" ? index.cards.get(row.path)?.source ?? row : row;
      showMenu({ x: event.clientX, y: event.clientY, rename, target });
    }
  }

  function dragTreeItem(path: string, event: React.DragEvent) {
    const sources = treePaths.has(path)
      ? (canTransfer ? targets.filePaths : [])
      : actionablePaths([path], currentFolder);
    if (!sources.length || sources.some(p => !actionsFor(p, index.location, index, rootPaths).transfer)) {
      event.preventDefault();
      return;
    }
    if (!window.amba?.startFileDrag || sources.some(p => oneDriveRoot(p) || p.startsWith("amba-bytes:"))) {
      event.dataTransfer.setData(AMBA_DRAG_TYPE, path);
      event.dataTransfer.effectAllowed = "copyMove";
      return;
    }
    event.preventDefault();
    void window.amba.startFileDrag(sources).catch(err => notify(errorMessage(err), true));
  }

  function drop(event: React.DragEvent, destination: string) {
    const source = event.dataTransfer.getData(AMBA_DRAG_TYPE);
    let sources = window.amba?.takeFileDrop?.();
    if (!sources && source) {
      const path = index.cards.get(source)?.path ?? source;
      if (selectionBlocked && selectedPaths.has(path)) return;
      sources = selectedPaths.has(path) ? targets.filePaths : actionablePaths([source], currentFolder);
    }
    if (!sources?.length || !destination) return;
    const copy = event.ctrlKey || event.metaKey;
    const mode = copy || sources.some(oneDriveRoot) ? "copy" : "cut";
    void startTransfer({ sources, mode }, destination);
  }

  return (
    <div className="shell">
      <AddressBar value={addressValue} onSubmit={submitAddress} />

      <div
        className="main-row"
        onContextMenu={(event) => {
          event.preventDefault();
          // Cards handle their own menu. The surrounding grid represents the open folder.
          if (!(event.target as Element).closest(".center-body") || !currentFolder) return setMenu(null);
          const point = { x: event.clientX, y: event.clientY };
          if (folderView) {
            showMenu({ ...point, background: true, target: { path: currentFolder, isDir: true },
              rename: { kind: "folder", path: currentFolder, name: fileName(currentFolder) } });
          } else if (preview) showMenu({ ...point, target: preview });
        }}
        onClick={() => setMenu(null)}
      >
        <aside
          id="file-tree"
          className="pane file-tree"
          style={{ width: paneSizes.fileTreeWidth }}
          aria-label="File tree"
        >
          <FileTree
            view={treeView}
            setView={setTreeView}
            ready={ready}
            onRefresh={refreshTree}
            roots={treeRoots}
            networkStatus={networkStatus}
            currentFolder={currentFolder}
            refreshKey={treeRefreshKey}
            discoveryRevision={discoveryRevision}
            showHidden={treeHidden}
            requestedHidden={requestedHidden}
            onShowHiddenChange={setShowHidden}
            selectedPaths={treePaths}
            selectedShots={targets.shotPaths}
            focusPath={session.focus}
            loadChildren={loadChildren}
            onSelect={(item, event, rows) => void selectTreeRow(item, event, rows)}
            onContextSelect={(item, event, target) => void selectTreeRow(item, event, [], target)}
            onRename={beginRename}
            folderMove={folderMove}
            onOpenItem={openItem}
            onDragStartItem={dragTreeItem}
            onLoadError={(message) => notify(message, true)}
            onDropOnFolder={drop}
          />
        </aside>

        <div {...splitterProps("tree")} />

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
            drop(event, currentFolder);
          }}
        >
          <div className="pane-header">
            {folderView ? (selected.length > 1 ? "Selection" : "Folder") : "Viewer"}
            {!folderView && primary && (
              <FileName className="viewer-filename" name={preview?.name ?? primary.name} />
            )}
            {readOnly && <span>Read-only</span>}
            {folderView && <GalleryControls gallery={gallery} total={shots.length} />}
          </div>
          {folderView && gallery.expanded && <GalleryFilters gallery={gallery} />}
          <div className="pane-body center-body">
            {folderView ? (
              <FolderGrid
                key={currentFolder}
                zoom={gridZoom}
                onZoom={setGridZoom}
                view={gallery.view}
                summaries={gallery.summaries}
                emptyMessage={gallery.loading ? "Filtering photos…" : gallery.active
                  ? "No photos match these filters." : "This folder has no photoshots."}
                entries={imageEntries}
                previewName={(entry) => previewFile(entry, index).name}
                onVisible={setViewport}
                selectedPaths={selectedPaths}
                thumbnails={thumbnails}
                previewKeys={previewKeys}
                onSelect={(entry, event) => {
                  applySelection(
                    toSelection(entry), event, imageEntries.map(toSelection), previewFile(entry, index).path,
                  );
                }}
                onOpen={(entry) => void openItem(previewFile(entry, index), "card")}
                onContextMenuItem={(entry, event) => {
                  const target = previewFile(entry, index);
                  applyContextSelection(toSelection(entry), target.path);
                  showMenu({ x: event.clientX, y: event.clientY, target });
                }}
              />
            ) : textFile ? (
              <Suspense fallback={<div role="status">Loading text…</div>}>
                <TextViewer key={textFile.path} format={textFormat(textFile.name)!}
                  data={text.data} error={text.error}
                  onOpenWith={openFile ? () => void openWith(textFile.path).catch(err => notify(errorMessage(err), true)) : undefined}
                />
              </Suspense>
            ) : (
              <ImageViewer
                path={readOnly ? undefined : preview?.path}
                onEditReady={editPath && editPath === viewerPath ? () => setEditPath(undefined) : undefined}
                onExported={showExport}
                src={image.data}
                error={image.error}
                canGoPrevious={selectedImageIndex > 0}
                canGoNext={
                  selectedImageIndex >= 0 && selectedImageIndex < imageEntries.length - 1
                }
                onPrevious={() => selectImageAt(selectedImageIndex - 1)}
                onNext={() => selectImageAt(selectedImageIndex + 1)}
              />
            )}
          </div>
        </section>

        <div {...splitterProps("info")} />

        <aside
          id="info-pane"
          className="pane info-pane"
          style={{ width: paneSizes.infoPanelWidth }}
          aria-label="Image info and map"
        >
          <div className="info-stack">
            <div className="pane-header">Image info</div>
            <div className="pane-body info-body">
              <MetadataPanel
                metadata={metadata}
                fileName={infoFile?.name}
                selectionCount={selected.length}
                onRate={infoFile?.isJpeg && !readOnly && !selectionBlocked &&
                  actionsFor(infoFile.path, index.location, index).create ? saveRating : undefined}
                folderSummary={
                  details.error ?? (details.loading ? "Reading metadata…" : formatPath(session.folder.location?.displayPath ?? currentFolder))
                }
                selectedGeoCount={selectedGeoCount}
                folderItemCount={entries.length}
                folderJpegCount={shotCount}
                histogram={chart.data}
                histogramError={chart.error}
                histogramLoading={chart.loading}
              />
            </div>
            <div className="pane-header">
              Map
              {scanGps && <button type="button" className="scan-gps" onClick={scanGps}
                title="Read GPS metadata for all photos in this OneDrive folder">Scan GPS</button>}
            </div>
            <div className="pane-body map-body">
              <MapPanel
                points={geoPoints}
                selectedPath={primary?.path ?? selected[0]?.path ?? null}
                onSelectPoint={(path) => {
                  const entry = shots.find((item) => item.path === path);
                  if (entry) {
                    if (!matches.has(path)) gallery.setFilter(noFilter);
                    const item = toSelection(entry);
                    setSelection(selectionFromItems([item], folderView));
                  }
                }}
              />
            </div>
          </div>
        </aside>
      </div>

      {resultsOpen && <ResultsDialog reports={reports} onHide={() => setResultsOpen(false)}
        onDismiss={() => { setReports([]); setResultsOpen(false); }} />}
      <StatusBar
        reportCount={reports.length}
        onResults={() => setResultsOpen(true)}
        status={
          statusKind === "error"
            ? status
            : (operationsStatus(operations) ??
              (status ||
                selectionStatus({ selection, entries, preview, metadata, shotCount })))
        }
        statusKind={statusKind}
        appLabel={appLabel}
      />

      {menu ? (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          onEmpty={() => setMenu(null)}
          fileName={menuFile?.name}
          onOpen={() => openMenuFile(openDefault)}
          onEdit={editable && primary ? () => {
            setMenu(null);
            setSelection(selectionFromItems([primary]), session.focus);
            setEditPath(editable.source.path);
          } : undefined}
          onOpenWith={() => openMenuFile(openWith)}
          onRenderJpg={!readOnly && menuFile && /\.amba$/i.test(menuFile.name) && !operations.render
            ? () => openMenuFile(renderSettings) : undefined}
          onOpenInFileManager={menuTarget && canOpenInFileManager(menuTarget.path) ? () => {
            setMenu(null);
            const action = menuTarget.isDir ? "open folder" : "show file";
            void openInFileManager(menuTarget.path, menuTarget.isDir).catch(err =>
              notify(`Could not ${action} ${formatPath(menuTarget.path)}. ${errorMessage(err)}`, true));
          } : undefined}
          onOpenAiChat={chatTarget ? app => {
            setMenu(null);
            void openAiChat(app, chatTarget).catch(err => notify(errorMessage(err), true));
          } : undefined}
          renameKind={menuRename?.kind}
          onCopy={menuAction(!menu.background && canTransfer, () => copySelection("copy"))}
          onCut={menuAction(!menu.background && canCut, () => copySelection("cut"))}
          onRename={menuAction(canRename(menuRename), () => beginRename(menuRename))}
          onDelete={menuAction(!menu.background && canDelete, runDelete)}
          onSetPosition={menuAction(positionAvailable, editPosition)}
          onNewFolder={menuAction(writableFolder, () => beginNewFolder(menu.target.path))}
          onPaste={menuAction(writableFolder && !!menu.canPaste, () => pasteInto(menu.target.path))}
        />
      ) : null}

      {renameTarget ? (
        <RenameDialog
          target={renameTarget}
          onCommit={commitRename}
          onCancel={() => setRenameTarget(null)}
        />
      ) : null}

      {deleteTargets ? (
        <DeleteDialog
          targets={deleteTargets.confirmed}
          onConfirm={() => void confirmDelete()}
          onCancel={() => setDeleteTargets(null)}
        />
      ) : null}

      {conflictDialog && <ConflictDialog {...conflictDialog} />}
    </div>
  );
}

export default App;
