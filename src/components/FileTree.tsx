import { MouseEvent, useEffect, useMemo, useRef, useState } from "react";
import type { OpenFolderResult } from "../backend";
import { AMBA_DRAG_TYPE, parentPath as parentPathFromFormat, rebasePath } from "../format";
import { groupTreeEntries, visibleTreeRows, type TreeEntry } from "../session";
import type { FolderEntry, RenameTarget, SelectionItem, TreeLocation } from "../types";
import { FileName } from "./FileName";

type FileTreeProps = {
  ready: boolean;
  onRefresh: () => void;
  roots: TreeLocation[];
  currentFolder: string;
  showHidden: boolean;
  selectedPaths: Set<string>;
  loadChildren: (path: string) => Promise<OpenFolderResult>;
  onSelect: (item: SelectionItem, event: MouseEvent, rows: SelectionItem[]) => void;
  onContextSelect: (item: SelectionItem, event: MouseEvent, rename: RenameTarget) => void;
  onRename: (target: RenameTarget) => void;
  folderMove: [string, string] | null;
  onOpenFolder: (path: string) => void;
  onOpenItem?: (item: SelectionItem) => void;
  onDropOnFolder?: (sourcePath: string, destFolder: string, copy: boolean) => void;
  onLoadError: (message: string) => void;
  refreshKey?: number;
};

type TreeNodeState = {
  expanded: boolean;
  loading: boolean;
  children: ReturnType<typeof treeListing> | null;
};

type View = "folders" | "shots";
const VIEW_KEY = "amba.fileTreeView";

function revealRow(row: HTMLDivElement | null) {
  row?.scrollIntoView({ block: "nearest", inline: "nearest" });
}

function stripTrailingSeparators(path: string): string {
  if (!path) {
    return path;
  }
  if (path === "/" || /^[A-Za-z]:[\\/]?$/.test(path)) {
    return path.endsWith("\\") || path.endsWith("/") ? path : path;
  }
  const stripped = path.replace(/[\\/]+$/, "");
  return stripped || path;
}

function normalizeComparable(path: string): string {
  const stripped = stripTrailingSeparators(path);
  if (/^smb:\/\//i.test(stripped)) {
    return stripped.toLowerCase();
  }
  if (/^[A-Za-z]:/.test(stripped)) {
    return stripped.replace(/\//g, "\\").toLowerCase();
  }
  return stripped;
}

function pathsEqual(left: string, right: string): boolean {
  return normalizeComparable(left) === normalizeComparable(right);
}

function parentPath(path: string): string | null {
  if (path.startsWith("amba-bytes:") || /^(smb|device):\/\//i.test(path.trim())) {
    const parent = parentPathFromFormat(path);
    return parent === path ? null : parent;
  }
  const trimmed = stripTrailingSeparators(path);
  if (!trimmed || trimmed === "/") {
    return null;
  }
  if (/^[A-Za-z]:$/.test(trimmed) || /^[A-Za-z]:[\\/]$/.test(path)) {
    return null;
  }
  const index = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  if (index < 0) {
    return null;
  }
  if (index === 0) {
    return "/";
  }
  const parent = trimmed.slice(0, index);
  if (/^[A-Za-z]:$/.test(parent)) {
    return `${parent}\\`;
  }
  return parent;
}

function isUnderOrEqual(root: string, path: string): boolean {
  const normalizedRoot = normalizeComparable(root);
  const normalizedPath = normalizeComparable(path);
  if (normalizedRoot === normalizedPath) {
    return true;
  }
  if (normalizedRoot === "/") {
    return normalizedPath.startsWith("/");
  }
  if (/^[a-z]:$/.test(normalizedRoot) || /^[a-z]:\\$/.test(normalizedRoot)) {
    return normalizedPath.startsWith(normalizedRoot.slice(0, 2));
  }
  return (
    normalizedPath.startsWith(`${normalizedRoot}/`) ||
    normalizedPath.startsWith(`${normalizedRoot}\\`)
  );
}

function ancestorChain(treeRoot: string, current: string): string[] {
  if (!treeRoot || !current || !isUnderOrEqual(treeRoot, current)) {
    return treeRoot ? [treeRoot] : [];
  }
  const chain: string[] = [];
  let cursor: string | null = current;
  const seen = new Set<string>();
  while (cursor && !seen.has(stripTrailingSeparators(cursor))) {
    seen.add(stripTrailingSeparators(cursor));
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

function LocationIcon({ kind }: { kind: TreeLocation["kind"] }) {
  const paths = {
    home: "M1.5 7.5 8 2l6.5 5.5M3 6.5V14h3.5V9.5h3V14H13V6.5",
    server: "M1.5 2.5h13v9h-13zM8 11.5v2M5 14h6",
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

function rootEntry({ name, path }: TreeLocation): FolderEntry {
  return {
    name,
    path,
    isDir: true,
    isJpeg: false,
    isHidden: false,
    size: 0,
    modifiedMs: null,
    createdMs: null,
  };
}

export function FileTree({
  ready,
  onRefresh,
  roots,
  currentFolder: folderPath,
  showHidden,
  selectedPaths,
  loadChildren,
  onSelect,
  onContextSelect,
  onRename,
  folderMove,
  onOpenFolder,
  onOpenItem,
  onDropOnFolder,
  onLoadError,
  refreshKey = 0,
}: FileTreeProps) {
  const rootPaths = roots.map((root) => root.path);
  const rootsKey = JSON.stringify(rootPaths);
  const [nodes, setNodes] = useState<Record<string, TreeNodeState>>({});
  const [view, setView] = useState<View>(() =>
    localStorage.getItem(VIEW_KEY) === "folders" ? "folders" : "shots",
  );
  const [openedShots, setOpenedShots] = useState<Set<string>>(new Set());
  const [foldedSelection, setFoldedSelection] = useState(false);
  const visibleNodes = useMemo(() => Object.fromEntries(
    Object.entries(nodes).map(([path, node]) => [
      path, { ...node, children: node.children?.[view] ?? null },
    ]),
  ), [nodes, view]);
  const selectedPath = selectedPaths.size === 1 ? [...selectedPaths][0] : null;
  const selectedShot = useMemo(() => {
    if (!selectedPath || view !== "shots") return null;
    return visibleNodes[folderPath]?.children?.find((entry) =>
      "shotFiles" in entry && entry.shotFiles.some((file) => file.path === selectedPath),
    )?.path;
  }, [folderPath, selectedPath, visibleNodes, view]);
  // Follow the viewer without leaving every shot expanded after arrow navigation.
  useEffect(() => setFoldedSelection(false), [selectedPath, view]);
  const expandedShots = selectedShot && !foldedSelection
    ? new Set(openedShots).add(selectedShot)
    : openedShots;

  function toggleShot(path: string) {
    const collapse = expandedShots.has(path);
    if (path === selectedShot) setFoldedSelection(collapse);
    setOpenedShots((prev) => {
      const next = new Set(prev);
      if (collapse) next.delete(path);
      else next.add(path);
      return next;
    });
  }

  const nodesRef = useRef(nodes);
  const loadSeqRef = useRef(0);
  const nodeRequests = useRef(new Map<string, number>());
  const collapsedRef = useRef<Set<string>>(new Set());
  const previousFolderRef = useRef(folderPath);
  nodesRef.current = nodes;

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
  }, [folderMove]);

  useEffect(() => {
    const seq = ++loadSeqRef.current;
    let cancelled = false;

    async function loadPath(path: string, expanded: boolean) {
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
              children: prev[path]?.children ?? null,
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
      // Prefer a Home or mounted-volume shortcut over its containing drive.
      const activeRoot = rootPaths
        .filter((path) => folderPath && isUnderOrEqual(path, folderPath))
        .sort((a, b) => b.length - a.length)[0];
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
  }, [rootsKey, folderPath, refreshKey, showHidden, loadChildren]);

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
        [path]: { expanded: true, loading: false, children },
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

  function renderEntries(entries: TreeEntry[], depth: number) {
    return entries.map((entry, index) => {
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
        return (
          <li key={`shot:${entry.path}`}>
            <button
              type="button"
              className={`tree-item tree-shot${!expanded && entry.path === selectedShot ? " selected" : ""}`}
              style={{ paddingLeft: 8 + depth * 12 }}
              aria-expanded={expanded}
              title={entry.name}
              onClick={() => toggleShot(entry.path)}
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
              <span className="shot-count">{entry.shotFiles.length}</span>
            </button>
            {expanded && (
              <ul className="tree-list">{renderEntries(entry.shotFiles, depth + 1)}</ul>
            )}
          </li>
        );
      }
      const node = visibleNodes[entry.path];
      const selected = selectedPaths.has(entry.path);
      const isCurrentFolder =
        entry.isDir && folderPath !== "" && pathsEqual(entry.path, folderPath);
      return (
        <li key={entry.path}>
          <div
            ref={selected && selectedPaths.size === 1 ? revealRow : undefined}
            className={`tree-item${selected ? " selected" : ""}${entry.isDir ? " folder" : ""}${
              isCurrentFolder ? " current-folder" : ""
            }`}
            style={{ paddingLeft: 8 + depth * 12 }}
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
              const source = event.dataTransfer.getData(AMBA_DRAG_TYPE);
              if (source) {
                onDropOnFolder?.(source, entry.path, event.ctrlKey || event.metaKey);
              }
            }}
            onContextMenu={(event) => {
              event.preventDefault();
              event.stopPropagation();
              onContextSelect(
                {
                  path: entry.path,
                  name: entry.name,
                  isDir: entry.isDir,
                  isJpeg: entry.isJpeg,
                },
                event,
                rename,
              );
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
            ) : (
              <span className="tree-twist" />
            )}
            <button
              type="button"
              className="tree-label"
              onKeyDown={renameKey}
              title={depth === 0 ? entry.path : entry.name}
              draggable
              onDragStart={(event) => {
                event.dataTransfer.setData(AMBA_DRAG_TYPE, entry.path);
                event.dataTransfer.effectAllowed = "copyMove";
              }}
              onClick={(event) =>
                onSelect(
                  {
                    path: entry.path,
                    name: entry.name,
                    isDir: entry.isDir,
                    isJpeg: entry.isJpeg,
                  },
                  event,
                  visibleRows,
                )
              }
              onDoubleClick={() => {
                if (entry.isDir) {
                  onOpenFolder(entry.path);
                  return;
                }
                onOpenItem?.({
                  path: entry.path,
                  name: entry.name,
                  isDir: entry.isDir,
                  isJpeg: entry.isJpeg,
                });
              }}
            >
              {depth === 0 && <LocationIcon kind={roots[index].kind} />}
              {depth > 0 && entry.isDir && <TreeIcon kind="folders" />}
              {entry.isDir ? (
                <span className="tree-name">{entry.name}</span>
              ) : (
                <FileName className="tree-name" name={entry.name} />
              )}
            </button>
          </div>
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

  const rootEntries = roots.map(rootEntry);
  const visibleRows = visibleTreeRows(rootEntries, visibleNodes, expandedShots);

  return (
    <>
      <div className="pane-header files-header">
        <div className="tree-views" role="group" aria-label="File tree view">
          {(["folders", "shots"] as const).map((mode) => (
            <button
              type="button"
              key={mode}
              aria-pressed={view === mode}
              title={mode === "folders" ? "Show individual files" : "Group files by photoshot"}
              onClick={() => {
                setView(mode);
                localStorage.setItem(VIEW_KEY, mode);
              }}
            >
              <TreeIcon kind={mode} />
              {mode === "folders" ? "Folders" : "Shots"}
            </button>
          ))}
        </div>
        <button
          type="button"
          disabled={!ready}
          onClick={onRefresh}
          aria-label="Refresh file tree"
          title="Refresh drives, folders and network computers"
        >
          <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M13.5 6A5.7 5.7 0 1 0 13 11M13.5 2v4h-4" fill="none" stroke="currentColor" strokeWidth="1.5" />
          </svg>
        </button>
      </div>
      <div className="pane-body">
        {rootEntries.length === 0 ? <p className="placeholder">No folder loaded.</p> : null}
        <ul className="tree-list">{renderEntries(rootEntries, 0)}</ul>
      </div>
    </>
  );
}
