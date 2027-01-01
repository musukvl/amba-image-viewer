import { MouseEvent, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { oneDriveRoot } from "../storage";
import type { OpenFolderResult } from "../backend";
import { formatPath, parentPath, locationKey, pathsEqual, isFolderAncestor as isUnderOrEqual, rebasePath } from "../format";
import { groupTreeEntries, toSelection, visibleTreeRows, type SelectionScope, type TreeEntry } from "../session";
import type { FolderEntry, RenameTarget, SelectionItem, TreeLocation } from "../types";
import { TreeFileIcon } from "./TreeFileIcon";
import { FileName } from "./FileName";
import { FileTreeOptions } from "./FileTreeOptions";

type FileTreeProps = {
  view: View;
  setView: (view: View) => void;
  ready: boolean;
  onRefresh: () => void;
  roots: TreeLocation[];
  networkStatus: string;
  currentFolder: string;
  showHidden: boolean;
  requestedHidden: boolean;
  onShowHiddenChange: (value: boolean) => void;
  selectedPaths: Set<string>;
  selectedShots: Set<string>;
  focusPath: string | null;
  loadChildren: (path: string) => Promise<OpenFolderResult>;
  onSelect: (item: SelectionItem, event: MouseEvent, rows: SelectionItem[]) => void;
  onContextSelect: (item: SelectionItem, event: MouseEvent, rename: RenameTarget) => void;
  onRename: (target: RenameTarget) => void;
  folderMove: [string, string] | null;
  onOpenItem: (item: SelectionItem, scope: SelectionScope) => void;
  onDragStartItem: (path: string, event: React.DragEvent) => void;
  onDropOnFolder: (event: React.DragEvent, destFolder: string) => void;
  onLoadError: (message: string) => void;
  refreshKey?: number;
  discoveryRevision?: number;
};

type TreeNodeState = {
  expanded: boolean;
  loading: boolean;
  revision?: number;
  hidden?: boolean;
  children: ReturnType<typeof treeListing> | null;
};

type View = "folders" | "shots";
const VIEW_KEY = "amba.fileTreeView";

export function useTreeView() {
  return useState<View>(() => localStorage.getItem(VIEW_KEY) === "folders" ? "folders" : "shots");
}

function revealRow(row: HTMLElement | null) {
  row?.scrollIntoView({ block: "nearest", inline: "nearest" });
}

function moveTreeFocus(event: React.KeyboardEvent<HTMLDivElement>) {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  if (!(event.target instanceof HTMLButtonElement)) return;
  const rows = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>(
    ".tree-label, .tree-shot, .tree-network",
  ));
  const index = rows.indexOf(event.target);
  if (index < 0) return;
  event.preventDefault();
  const next = rows[index + (event.key === "ArrowDown" ? 1 : -1)];
  if (!next) return;
  next.focus({ preventScroll: true });
  next.scrollIntoView({ block: "nearest", inline: "nearest" });
  // Group and network headers take focus without toggling their contents.
  if (next.matches(".tree-label")) next.click();
}

function ancestorChain(treeRoot: string, current: string): string[] {
  if (!treeRoot || !current || !isUnderOrEqual(treeRoot, current)) {
    return treeRoot ? [treeRoot] : [];
  }
  const chain: string[] = [];
  let cursor = current;
  const seen = new Set<string>();
  while (cursor && !seen.has(locationKey(cursor))) {
    seen.add(locationKey(cursor));
    chain.push(cursor);
    if (pathsEqual(cursor, treeRoot)) {
      break;
    }
    cursor = parentPath(cursor);
  }
  if (chain.length === 0 || !pathsEqual(chain[chain.length - 1], treeRoot)) {
    chain.push(treeRoot);
  }
  return chain.reverse();
}

function sortEntries<T extends TreeEntry>(entries: T[]): T[] {
  return entries
    .map((entry, index) => ({ entry, index }))
    .sort((left, right) => {
      if (left.entry.isDir !== right.entry.isDir) {
        return left.entry.isDir ? -1 : 1;
      }
      const byName = left.entry.name
        .toLowerCase()
        .localeCompare(right.entry.name.toLowerCase());
      return byName !== 0 ? byName : left.index - right.index;
    })
    .map((item) => item.entry);
}

function treeListing({ entries, shots }: OpenFolderResult) {
  const folders = sortEntries(entries);
  const grouped = groupTreeEntries(entries, shots);
  return { folders, shots: grouped === entries ? folders : sortEntries(grouped) };
}

function TreeIcon({ kind }: { kind: View }) {
  return (
    <svg className={`tree-icon ${kind}`} viewBox="0 0 16 16" aria-hidden="true">
      {kind === "folders" ? (
        <path d="M1.5 3h5l1.5 2h6.5v8h-13zM2 7h12" />
      ) : (
        <>
          <path d="M1.5 5h3l1.5-2h4l1.5 2h3v8h-13z" />
          <circle cx="8" cy="8.8" r="2.5" />
        </>
      )}
    </svg>
  );
}

function LocationIcon({ kind }: { kind: TreeLocation["kind"] | "network" }) {
  const paths = {
    network: "M5.5 1.5h5v4h-5zM8 5.5v3M3.5 11V8.5h9V11M1 11h5v3.5H1zM10 11h5v3.5h-5z",
    home: "M1.5 7.5 8 2l6.5 5.5M3 6.5V14h3.5V9.5h3V14H13V6.5",
    server: "M1.5 2.5h13v9h-13zM8 11.5v2M5 14h6",
    cloud: "M4 12.5a3 3 0 0 1-.2-6 4.5 4.5 0 0 1 8.7.7 2.7 2.7 0 0 1-.2 5.3Z",
    phone: "M4 1.5h8v13H4zM7 12.5h2",
    storage: "M3 5.5h10v9H3zM5 5.5v-4h6v4M6 11.5h4",
    drive: "M1.5 9 4 3.5h8L14.5 9v4h-13zM1.5 9h13M10 11h2",
  };
  return (
    <svg className="location-icon" viewBox="0 0 16 16" aria-hidden="true">
      <path d={paths[kind]} />
    </svg>
  );
}

function rootEntry(location: TreeLocation): FolderEntry & TreeLocation {
  return {
    ...location,
    isDir: true,
    isJpeg: false,
    isHidden: false,
    size: 0,
    modifiedMs: null,
    createdMs: null,
  };
}

export function FileTree({
  view,
  setView,
  ready,
  onRefresh,
  roots,
  networkStatus,
  currentFolder: folderPath,
  showHidden,
  requestedHidden,
  onShowHiddenChange,
  selectedPaths,
  selectedShots,
  focusPath,
  loadChildren,
  onSelect,
  onContextSelect,
  onRename,
  folderMove,
  onOpenItem,
  onDragStartItem,
  onDropOnFolder,
  onLoadError,
  refreshKey = 0,
  discoveryRevision = 0,
}: FileTreeProps) {
  // Network is a disclosure, never a path for selection, file actions or I/O.
  const [networkExpanded, setNetworkExpanded] = useState(false);
  useEffect(() => {
    if (/^smb:\/\//i.test(folderPath)) setNetworkExpanded(true);
  }, [folderPath]);
  const rootEntries = roots.filter(root => root.kind !== "server").map(rootEntry);
  const servers = networkExpanded ? roots.filter(root => root.kind === "server").map(rootEntry) : [];
  const visibleRoots = [...rootEntries, ...servers];
  const rootPaths = visibleRoots.map(root => root.path);
  const rootsKey = JSON.stringify(rootPaths);
  // Only a new ancestor (e.g. a mounted volume) changes the active branch.
  // Discovering an unrelated device must not restart local directory reads.
  const activeRoot = useMemo(() => rootPaths
    .filter(path => folderPath && isUnderOrEqual(path, folderPath))
    .sort((a, b) => b.length - a.length)[0], [rootsKey, folderPath]);
  const [nodes, setNodes] = useState<Record<string, TreeNodeState>>({});
  const [openedShots, setOpenedShots] = useState<Set<string>>(new Set());
  const [foldedExports, setFoldedExports] = useState<Set<string>>(new Set());
  const [foldedPath, setFoldedPath] = useState<string | null>(null);
  const visibleNodes = useMemo(() => Object.fromEntries(
    Object.entries(nodes).map(([path, node]) => [
      path, { ...node, children: node.children?.[view] ?? null },
    ]),
  ), [nodes, view]);
  const selectedPath = selectedPaths.size === 1 ? [...selectedPaths][0] : null;
  const focusRow = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    // Keep keyboard commands on the remaining row after Ctrl-click or going up.
    const active = document.activeElement;
    if (!(active instanceof HTMLButtonElement) || !active.matches(".tree-label")) return;
    if (focusRow.current) focusRow.current.focus({ preventScroll: true });
    else active.blur();
  }, [folderPath, focusPath, selectedPaths.size]);
  const selectedShot = useMemo(() => {
    if (!selectedPath || view !== "shots") return null;
    return visibleNodes[folderPath]?.children?.find((entry) =>
      "shotFiles" in entry && entry.shotFiles.some(file =>
        file.path === selectedPath || file.exportSettings?.path === selectedPath),
    )?.path;
  }, [folderPath, selectedPath, visibleNodes, view]);
  // Follow the viewer without leaving every shot expanded after arrow navigation.
  useEffect(() => {
    // A header click can collapse the group and switch from a child to the
    // default preview in one render. Keep that preview folded until we move on.
    setFoldedPath(path => path === selectedPath ? path : null);
    if (selectedPath) setFoldedExports(prev => {
      if (!prev.has(selectedPath)) return prev;
      const next = new Set(prev);
      next.delete(selectedPath);
      return next;
    });
  }, [selectedPath, view]);
  const expandedShots = selectedShot && selectedPath !== foldedPath
    ? new Set(openedShots).add(selectedShot)
    : openedShots;

  function toggleShot(path: string, previewPath?: string) {
    const collapse = expandedShots.has(path);
    if (previewPath || path === selectedShot) {
      setFoldedPath(collapse ? previewPath ?? selectedPath : null);
    }
    setOpenedShots((prev) => {
      const next = new Set(prev);
      if (collapse) next.delete(path);
      else next.add(path);
      return next;
    });
  }

  function toggleExport(path: string) {
    setFoldedExports(prev => {
      const next = new Set(prev);
      if (!next.delete(path)) next.add(path);
      return next;
    });
  }

  const nodesRef = useRef(nodes);
  const loadSeqRef = useRef(0);
  const nodeRequests = useRef(new Map<string, number>());
  const collapsedRef = useRef<Set<string>>(new Set());
  const previousFolderRef = useRef(folderPath);
  nodesRef.current = nodes;

  function collapseAll() {
    // Discard pending loads and keep refreshes from reopening the current path.
    loadSeqRef.current++;
    nodeRequests.current.clear();
    collapsedRef.current = new Set(rootPaths.flatMap(root => ancestorChain(root, folderPath)));
    nodesRef.current = {};
    setNodes(nodesRef.current);
    setNetworkExpanded(false);
    setOpenedShots(new Set());
    setFoldedExports(new Set());
    setFoldedPath(selectedPath);
  }

  useEffect(() => {
    if (!folderMove) return;
    const [from, to] = folderMove;
    const moved = Object.fromEntries(Object.entries(nodesRef.current).map(([path, node]) => {
      const next = rebasePath(path, from, to);
      return [next, next === path ? node : { ...node, children: null, loading: false }];
    }));
    nodesRef.current = moved;
    setNodes(moved);
    setOpenedShots((prev) => new Set([...prev].map((path) => rebasePath(path, from, to))));
    setFoldedExports(prev => new Set([...prev].map(path => rebasePath(path, from, to))));
  }, [folderMove]);

  useEffect(() => {
    const seq = ++loadSeqRef.current;
    let cancelled = false;

    async function loadPath(path: string, expanded: boolean) {
      // Changing local folders must not re-enumerate a large remote album.
      const cloud = oneDriveRoot(path);
      const node = nodesRef.current[path];
      if (cloud && path !== folderPath && node?.expanded && node.children && !node.loading &&
          node.revision === discoveryRevision && node.hidden === showHidden) return;
      const version = nodeRequests.current.get(path);
      setNodes((prev) => ({
        ...prev,
        [path]: {
          expanded: expanded || prev[path]?.expanded || false,
          loading: true,
          children: prev[path]?.children ?? null,
        },
      }));
      try {
        const children = treeListing(await loadChildren(path));
        if (
          cancelled ||
          seq !== loadSeqRef.current ||
          version !== nodeRequests.current.get(path)
        ) {
          return;
        }
        setNodes((prev) => ({
          ...prev,
          [path]: {
            expanded: expanded || prev[path]?.expanded || false,
            loading: false,
            revision: discoveryRevision,
            hidden: showHidden,
            children,
          },
        }));
      } catch (err: unknown) {
        if (
          !cancelled &&
          seq === loadSeqRef.current &&
          version === nodeRequests.current.get(path)
        ) {
          onLoadError(err instanceof Error ? err.message : String(err));
          setNodes((prev) => ({
            ...prev,
            [path]: {
              expanded: expanded || prev[path]?.expanded || false,
              loading: false,
              children: null,
            },
          }));
        }
      }
    }

    async function syncTree() {
      if (rootPaths.length === 0) {
        setNodes({});
        return;
      }

      if (previousFolderRef.current !== folderPath) {
        previousFolderRef.current = folderPath;
        collapsedRef.current.clear();
      }
      const chain = activeRoot ? ancestorChain(activeRoot, folderPath) : [];
      const expanded = new Set(chain);
      for (const [path, node] of Object.entries(nodesRef.current)) {
        if (node.expanded && rootPaths.some((root) => isUnderOrEqual(root, path))) {
          expanded.add(path);
        }
      }

      for (const path of expanded) {
        if (cancelled || seq !== loadSeqRef.current) {
          return;
        }
        if (!collapsedRef.current.has(path)) await loadPath(path, true);
      }
    }

    void syncTree();
    return () => {
      cancelled = true;
    };
  }, [activeRoot, folderPath, refreshKey, discoveryRevision, showHidden, loadChildren]);

  async function toggleFolder(path: string) {
    const current = nodesRef.current[path];
    const seq = loadSeqRef.current;
    const version = (nodeRequests.current.get(path) ?? 0) + 1;
    nodeRequests.current.set(path, version);
    const stale = () =>
      seq !== loadSeqRef.current || version !== nodeRequests.current.get(path);
    if (current?.expanded) {
      collapsedRef.current.add(path);
      setNodes((prev) => ({
        ...prev,
        [path]: { ...(prev[path] ?? { loading: false, children: null }), expanded: false },
      }));
      return;
    }
    collapsedRef.current.delete(path);
    setNodes((prev) => ({
      ...prev,
      [path]: {
        expanded: true,
        loading: true,
        children: prev[path]?.children ?? null,
      },
    }));
    try {
      const children = treeListing(await loadChildren(path));
      if (stale()) return;
      setNodes((prev) => ({
        ...prev,
        [path]: { expanded: true, loading: false, revision: discoveryRevision, hidden: showHidden, children },
      }));
    } catch (err: unknown) {
      if (stale()) return;
      onLoadError(err instanceof Error ? err.message : String(err));
      setNodes((prev) => ({
        ...prev,
        [path]: { expanded: true, loading: false, children: null },
      }));
    }
  }

  function renderEntries(entries: (TreeEntry | ReturnType<typeof rootEntry>)[], depth: number, wholeShot = false) {
    return entries.map((entry) => {
      const rename: RenameTarget = {
        kind: "shotFiles" in entry ? "shot" : entry.isDir ? "folder" : "file",
        path: entry.path,
        name: entry.name,
      };
      function renameKey(event: React.KeyboardEvent) {
        if (event.key !== "F2") return;
        event.preventDefault();
        if (!event.repeat) onRename(rename);
      }
      if ("shotFiles" in entry) {
        const expanded = expandedShots.has(entry.path);
        const selected = selectedShots.has(entry.path) || (!expanded && selectedPaths.size > 0 &&
          entry.shotFiles.some(file => selectedPaths.has(file.path) ||
            (file.exportSettings && selectedPaths.has(file.exportSettings.path))));
        return (
          <li key={`shot:${entry.path}`}>
            <button
              type="button"
              ref={selected && selectedPath ? revealRow : undefined}
              className={`tree-item tree-shot${selected ? " selected" : ""}`}
              style={{ paddingLeft: 8 + depth * 10 }}
              aria-expanded={expanded}
              title={entry.name}
              draggable
              onDragStart={event => onDragStartItem(entry.path, event)}
              onClick={event => {
                const open = !event.ctrlKey && !event.metaKey && !event.shiftKey;
                toggleShot(entry.path, open ? entry.preview.path : undefined);
                if (open) onOpenItem(toSelection(entry.preview), "card");
              }}
              onKeyDown={renameKey}
              onContextMenu={(event) => {
                event.preventDefault();
                event.stopPropagation();
                onContextSelect(
                  { name: entry.name, path: entry.path, isDir: false, isJpeg: true },
                  event,
                  rename,
                );
              }}
            >
              <span className="tree-twist" aria-hidden="true">{expanded ? "▾" : "▸"}</span>
              <TreeIcon kind="shots" />
              <span className="tree-name">{entry.name}</span>
            </button>
            {expanded && (
              <ul className="tree-list">{renderEntries(entry.shotFiles, depth + 1, selected)}</ul>
            )}
          </li>
        );
      }
      const node = visibleNodes[entry.path];
      const settings = "exportSettings" in entry ? entry.exportSettings : undefined;
      const folded = settings && foldedExports.has(settings.path);
      const openRow = () => onOpenItem(toSelection(entry), "row");
      const selected = !wholeShot && selectedPaths.has(entry.path);
      const isCurrentFolder =
        entry.isDir && folderPath !== "" && pathsEqual(entry.path, folderPath);
      const reveal = selectedPaths.size ? selected && entry.path === selectedPath : isCurrentFolder;
      return (
        <li key={entry.path} className={settings ? "tree-export" : undefined}>
          <div
            ref={reveal ? revealRow : undefined}
            className={`tree-item${selected ? " selected" : ""}${entry.isDir ? " folder" : ""}${
              isCurrentFolder ? " current-folder" : ""
            }`}
            style={{ paddingLeft: 8 + depth * 10 }}
            onDragOver={(event) => {
              if (entry.isDir) {
                event.preventDefault();
              }
            }}
            onDrop={(event) => {
              if (!entry.isDir) {
                return;
              }
              event.preventDefault();
              event.stopPropagation();
              onDropOnFolder(event, entry.path);
            }}
            onContextMenu={(event) => {
              event.preventDefault();
              event.stopPropagation();
              onContextSelect(toSelection(entry), event, rename);
            }}
          >
            {entry.isDir ? (
              <button
                type="button"
                className="tree-twist"
                aria-label={node?.expanded ? "Collapse folder" : "Expand folder"}
                onClick={() => void toggleFolder(entry.path)}
              >
                {node?.expanded ? "▾" : "▸"}
              </button>
            ) : settings ? (
              <button
                type="button"
                className="tree-twist"
                aria-label={`${folded ? "Show" : "Hide"} ${settings.name}`}
                aria-expanded={!folded}
                onClick={() => toggleExport(settings.path)}
              >
                {folded ? "▸" : "▾"}
              </button>
            ) : (
              <span className="tree-twist" />
            )}
            <button
              type="button"
              className="tree-label"
              ref={(selectedPaths.size ? entry.path === focusPath : isCurrentFolder) ? focusRow : undefined}
              onKeyDown={(event) => {
                if (event.key !== "Enter") return renameKey(event);
                event.preventDefault();
                if (!event.repeat) openRow();
              }}
              title={"kind" in entry ? formatPath(entry.path) : entry.name}
              draggable={!("kind" in entry)}
              onDragStart={event => onDragStartItem(entry.path, event)}
              onClick={(event) => onSelect(toSelection(entry), event, visibleRows)}
              onDoubleClick={openRow}
            >
              {"kind" in entry ? <LocationIcon kind={entry.kind} /> : entry.isDir ? (
                <TreeIcon kind="folders" />
              ) : (
                <TreeFileIcon entry={entry} />
              )}
              {entry.isDir ? (
                <span className="tree-name">{entry.name}</span>
              ) : (
                <FileName className="tree-name" name={entry.name} />
              )}
            </button>
          </div>
          {settings && !folded && (
            <ul className="tree-list">{renderEntries([settings], depth + 1)}</ul>
          )}
          {entry.isDir && node?.expanded ? (
            node.loading && node.children == null ? (
              <p className="placeholder tree-loading">Loading…</p>
            ) : (
              <ul className="tree-list">{renderEntries(node.children ?? [], depth + 1)}</ul>
            )
          ) : null}
        </li>
      );
    });
  }

  const visibleRows = visibleTreeRows(visibleRoots, visibleNodes, expandedShots, foldedExports);

  return (
    <>
      <div className="pane-header files-header">
        <div className="tree-views" role="group" aria-label="File tree view">
          {(["folders", "shots"] as const).map((mode) => (
            <button
              type="button"
              key={mode}
              aria-label={mode === "folders" ? "Folders" : "Shots"}
              aria-pressed={view === mode}
              title={mode === "folders" ? "Show individual files" : "Group files by photoshot"}
              onClick={() => {
                setView(mode);
                localStorage.setItem(VIEW_KEY, mode);
              }}
            >
              <TreeIcon kind={mode} />
              <span>{mode === "folders" ? "Folders" : "Shots"}</span>
            </button>
          ))}
        </div>
        <button
          type="button"
          className="tree-refresh"
          disabled={!ready}
          onClick={onRefresh}
          aria-label="Refresh file tree"
          title="Refresh drives, folders and network computers"
        >
          <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M13.5 6A5.7 5.7 0 1 0 13 11M13.5 2v4h-4" fill="none" stroke="currentColor" strokeWidth="1.5" />
          </svg>
        </button>
        <FileTreeOptions
          ready={ready}
          showHidden={requestedHidden}
          onShowHiddenChange={onShowHiddenChange}
          onCollapseAll={collapseAll}
        />
      </div>
      <div className="pane-body" onKeyDown={moveTreeFocus}>
        <ul className="tree-list">
          {renderEntries(rootEntries, 0)}
          <li>
            <button
              type="button"
              className="tree-item tree-network"
              aria-expanded={networkExpanded}
              onClick={() => setNetworkExpanded(open => !open)}
              onContextMenu={event => {
                event.preventDefault();
                event.stopPropagation();
              }}
            >
              <span className="tree-twist" aria-hidden="true">{networkExpanded ? "▾" : "▸"}</span>
              <LocationIcon kind="network" />
              <span className="tree-name">Network</span>
            </button>
            {networkExpanded && (
              <ul className="tree-list">
                {renderEntries(servers, 1)}
                {(networkStatus || !servers.length) && <li className="placeholder tree-loading" role="status">
                  {networkStatus || "No computers found"}
                </li>}
              </ul>
            )}
          </li>
        </ul>
      </div>
    </>
  );
}
