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
  FolderEntry,
  PaneSizes,
  desktopAvailable,
  errorMessage,
  loadAppInfo,
  loadStartupState,
  openFolder,
  pingBackend,
  saveShellState,
} from "./backend";
import "./App.css";

const MIN_PANE_WIDTH = 140;
const MIN_CENTER_WIDTH = 220;
const SPLITTER_WIDTH = 5;

type Selection =
  | { kind: "folder"; path: string }
  | { kind: "file"; path: string; name: string };

function clampPaneSizes(
  sizes: PaneSizes,
  windowWidth: number,
): PaneSizes {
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
    infoPanelWidth = Math.max(
      MIN_PANE_WIDTH,
      available - fileTreeWidth,
    );
  }
  return { fileTreeWidth, infoPanelWidth };
}

function App() {
  const [ready, setReady] = useState(false);
  const [appLabel, setAppLabel] = useState("Amba");
  const [currentFolder, setCurrentFolder] = useState("");
  const [addressValue, setAddressValue] = useState("");
  const [entries, setEntries] = useState<FolderEntry[]>([]);
  const [selection, setSelection] = useState<Selection | null>(null);
  const [status, setStatus] = useState("Starting…");
  const [statusKind, setStatusKind] = useState<"info" | "error">("info");
  const [paneSizes, setPaneSizes] = useState<PaneSizes>(DEFAULT_PANE_SIZES);
  const persistReady = useRef(false);
  const lastFolderRef = useRef<string | null>(null);
  const paneSizesRef = useRef(paneSizes);
  const dragRef = useRef<{
    pane: "tree" | "info";
    startX: number;
    startTree: number;
    startInfo: number;
  } | null>(null);

  paneSizesRef.current = paneSizes;

  const jpegCount = useMemo(
    () => entries.filter((entry) => entry.isJpeg).length,
    [entries],
  );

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

  const showFolderStatus = useCallback(
    (path: string, itemCount: number, jpegs: number) => {
      setStatusKind("info");
      setStatus(`${itemCount} items, ${jpegs} JPEGs · ${path}`);
    },
    [],
  );

  const navigateTo = useCallback(
    async (path: string, persist: boolean) => {
      try {
        const opened = await openFolder(path);
        setCurrentFolder(opened.path);
        setAddressValue(opened.path);
        setEntries(opened.entries);
        setSelection({ kind: "folder", path: opened.path });
        lastFolderRef.current = opened.path;
        showFolderStatus(opened.path, opened.itemCount, opened.jpegCount);
        if (persist) {
          persistReady.current = true;
          await persistState();
        }
        return true;
      } catch (err: unknown) {
        setAddressValue(currentFolder || path);
        setStatusKind("error");
        setStatus(errorMessage(err));
        return false;
      }
    },
    [currentFolder, persistState, showFolderStatus],
  );

  useEffect(() => {
    let cancelled = false;

    async function boot() {
      if (!desktopAvailable()) {
        setStatusKind("error");
        setStatus("Desktop backend unavailable");
        setReady(true);
        return;
      }

      try {
        const [info, pong, startup] = await Promise.all([
          loadAppInfo(),
          pingBackend(),
          loadStartupState(),
        ]);
        if (cancelled) {
          return;
        }
        setAppLabel(`${info.name} ${info.version}`);
        setPaneSizes(clampPaneSizes(startup.paneSizes, window.innerWidth));
        if (startup.lastFolderMissing) {
          setStatusKind("info");
          setStatus("Last folder is unavailable; opened home folder");
        }
        const opened = await openFolder(startup.currentFolder);
        if (cancelled) {
          return;
        }
        setCurrentFolder(opened.path);
        setAddressValue(opened.path);
        setEntries(opened.entries);
        setSelection({ kind: "folder", path: opened.path });
        lastFolderRef.current = opened.path;
        persistReady.current = true;
        await persistState();
        if (startup.lastFolderMissing) {
          setStatus(
            `Last folder is unavailable; opened home folder · ${opened.itemCount} items, ${opened.jpegCount} JPEGs`,
          );
        } else {
          showFolderStatus(opened.path, opened.itemCount, opened.jpegCount);
        }
        if (pong !== "pong") {
          setStatusKind("error");
          setStatus("Backend ping failed");
        }
        setReady(true);
      } catch (err: unknown) {
        if (!cancelled) {
          setStatusKind("error");
          setStatus(errorMessage(err));
          setReady(true);
        }
      }
    }

    void boot();
    return () => {
      cancelled = true;
    };
  }, [persistState, showFolderStatus]);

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

  async function onAddressSubmit() {
    const typed = addressValue.trim();
    if (!typed) {
      setAddressValue(currentFolder);
      setStatusKind("error");
      setStatus("Path not found");
      return;
    }
    await navigateTo(typed, true);
  }

  function selectEntry(entry: FolderEntry) {
    if (entry.isDir) {
      void navigateTo(entry.path, true);
      return;
    }
    setSelection({ kind: "file", path: entry.path, name: entry.name });
    setStatusKind("info");
    setStatus(entry.name);
  }

  const selectedLabel =
    selection?.kind === "file" ? selection.name : currentFolder || "No folder";

  return (
    <div className="shell">
      <header className="address-bar" aria-label="Address bar">
        <span className="address-label">Path</span>
        <input
          className="address-input"
          value={addressValue}
          spellCheck={false}
          aria-label="Current folder path"
          onChange={(event) => setAddressValue(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              void onAddressSubmit();
            }
            if (event.key === "Escape") {
              setAddressValue(currentFolder);
            }
          }}
        />
      </header>

      <div className="main-row">
        <aside
          className="pane file-tree"
          style={{ width: paneSizes.fileTreeWidth }}
          aria-label="File tree"
        >
          <div className="pane-header">Files</div>
          <div className="pane-body">
            {entries.length === 0 ? (
              <p className="placeholder">This folder is empty.</p>
            ) : (
              <ul className="tree-list">
                {entries.map((entry) => {
                  const selected =
                    selection?.kind === "file"
                      ? selection.path === entry.path
                      : false;
                  return (
                    <li key={entry.path}>
                      <button
                        type="button"
                        className={`tree-item${selected ? " selected" : ""}${entry.isDir ? " folder" : ""}`}
                        onClick={() => selectEntry(entry)}
                      >
                        <span className="tree-icon" aria-hidden="true">
                          {entry.isDir ? "▸" : entry.isJpeg ? "▣" : "·"}
                        </span>
                        <span className="tree-name">{entry.name}</span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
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

        <section className="pane center-pane" aria-label="Viewer and folder grid">
          <div className="pane-header">
            {selection?.kind === "file" ? "Viewer" : "Folder"}
          </div>
          <div className="pane-body center-body">
            {selection?.kind === "file" ? (
              <div className="placeholder-card">
                <h2>{selection.name}</h2>
                <p>{selection.path}</p>
                <p className="placeholder">
                  JPEG viewing and file details will appear in this pane.
                </p>
              </div>
            ) : (
              <div className="placeholder-card">
                <h2>Folder grid</h2>
                <p>{currentFolder || "No folder open"}</p>
                <p className="placeholder">
                  {entries.length === 0
                    ? "No items in this folder."
                    : `${jpegCount} JPEG thumbnails will appear here.`}
                </p>
              </div>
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
              <p className="placeholder">
                Metadata for the current selection will appear here.
              </p>
              <dl className="meta-list">
                <div>
                  <dt>Selection</dt>
                  <dd>{selectedLabel}</dd>
                </div>
              </dl>
            </div>
            <div className="pane-header">Map</div>
            <div className="pane-body map-body">
              <div className="map-placeholder" aria-hidden="true" />
              <p className="placeholder">
                OpenStreetMap tiles will load here when a location is available.
              </p>
            </div>
          </div>
        </aside>
      </div>

      <footer
        className={`status-bar${statusKind === "error" ? " error" : ""}`}
        aria-label="Status bar"
      >
        <span className="status-text">{status}</span>
        <span className="status-app">{appLabel}</span>
      </footer>
    </div>
  );
}

export default App;
