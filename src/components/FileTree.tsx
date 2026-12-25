import { MouseEvent, useEffect, useRef, useState } from "react";
import { AMBA_DRAG_TYPE, parentPath as parentPathFromFormat } from "../format";
import { visibleTreeRows } from "../session";
import type { FolderEntry, SelectionItem } from "../types";

type FileTreeProps = {
  rootPath: string;
  showHidden: boolean;
  selectedPaths: Set<string>;
  loadChildren: (path: string) => Promise<FolderEntry[]>;
  onSelect: (item: SelectionItem, event: MouseEvent, rows: SelectionItem[]) => void;
  onContextSelect: (item: SelectionItem, event: MouseEvent) => void;
  onOpenFolder: (path: string) => void;
  onOpenItem?: (item: SelectionItem) => void;
  onDropOnFolder?: (sourcePath: string, destFolder: string, copy: boolean) => void;
  onLoadError: (message: string) => void;
  treeRoot?: string;
  roots?: string[];
  currentFolder?: string;
  refreshKey?: number;
};

type TreeNodeState = {
  expanded: boolean;
  loading: boolean;
  children: FolderEntry[] | null;
};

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

function displayName(path: string): string {
  const trimmed = stripTrailingSeparators(path);
  if (!trimmed || trimmed === "/" || /^[A-Za-z]:[\\/]?$/.test(trimmed)) {
    return path || trimmed || "/";
  }
  if (/^smb:\/\//i.test(trimmed)) {
    const rest = trimmed.slice(trimmed.toLowerCase().indexOf("smb://") + 6);
    const segment = rest.includes("/") ? rest.slice(rest.lastIndexOf("/") + 1) : rest;
    try {
      return decodeURIComponent(segment);
    } catch {
      return segment;
    }
  }
  const index = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  return index >= 0 ? trimmed.slice(index + 1) : trimmed;
}

function parentPath(path: string): string | null {
  if (path.startsWith("amba-bytes:") || /^smb:\/\//i.test(path.trim())) {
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

function sortEntries(entries: FolderEntry[]): FolderEntry[] {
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

function isNetworkRoot(path: string): boolean {
  return /^smb:\/\//i.test(path.trim());
}

function rootEntry(path: string): FolderEntry {
  return {
    name: displayName(path),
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
  rootPath,
  showHidden,
  selectedPaths,
  loadChildren,
  onSelect,
  onContextSelect,
  onOpenFolder,
  onOpenItem,
  onDropOnFolder,
  onLoadError,
  treeRoot,
  roots,
  currentFolder,
  refreshKey = 0,
}: FileTreeProps) {
  const treeRootPath = treeRoot || rootPath;
  const folderPath = currentFolder || rootPath;
  const rootPaths = roots && roots.length > 0 ? roots : treeRootPath ? [treeRootPath] : [];
  const rootsKey = rootPaths.join("|");
  const [nodes, setNodes] = useState<Record<string, TreeNodeState>>({});
  const nodesRef = useRef(nodes);
  const loadSeqRef = useRef(0);
  const nodeRequests = useRef(new Map<string, number>());
  const previousRootRef = useRef(rootsKey);
  const collapsedRef = useRef<Set<string>>(new Set());
  const previousFolderRef = useRef(folderPath);
  nodesRef.current = nodes;

  useEffect(() => {
    const seq = ++loadSeqRef.current;
    let cancelled = false;

    async function loadPath(path: string, expanded: boolean): Promise<FolderEntry[]> {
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
        const children = sortEntries(await loadChildren(path));
        if (
          cancelled ||
          seq !== loadSeqRef.current ||
          version !== nodeRequests.current.get(path)
        ) {
          return children;
        }
        setNodes((prev) => ({
          ...prev,
          [path]: {
            expanded: expanded || prev[path]?.expanded || false,
            loading: false,
            children,
          },
        }));
        return children;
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
              children: prev[path]?.children ?? [],
            },
          }));
        }
        return [];
      }
    }

    async function syncTree() {
      if (rootPaths.length === 0) {
        setNodes({});
        return;
      }

      const rootChanged = previousRootRef.current !== rootsKey;
      previousRootRef.current = rootsKey;
      if (rootChanged) {
        setNodes(
          Object.fromEntries(
            rootPaths.map((path) => [
              path,
              {
                expanded: !isNetworkRoot(path),
                loading: !isNetworkRoot(path),
                children: null,
              },
            ]),
          ),
        );
      }

      if (previousFolderRef.current !== folderPath) {
        previousFolderRef.current = folderPath;
        collapsedRef.current.clear();
      }
      const activeRoot =
        rootPaths.find((path) => folderPath && isUnderOrEqual(path, folderPath)) ??
        rootPaths[0];
      const chain = ancestorChain(activeRoot, folderPath).filter(
        (path) => !collapsedRef.current.has(path),
      );
      const expanded = new Set<string>([
        ...rootPaths.filter(
          (path) =>
            !collapsedRef.current.has(path) &&
            (!isNetworkRoot(path) || Boolean(folderPath && isUnderOrEqual(path, folderPath))),
        ),
        ...chain,
      ]);
      if (!rootChanged) {
        for (const [path, node] of Object.entries(nodesRef.current)) {
          if (node.expanded) {
            expanded.add(path);
          }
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
      const children = sortEntries(await loadChildren(path));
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
        [path]: { expanded: true, loading: false, children: [] },
      }));
    }
  }

  function renderEntries(entries: FolderEntry[], depth: number) {
    return entries.map((entry) => {
      const node = nodes[entry.path];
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
              <span className="tree-name">{entry.name}</span>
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

  const loadingRoots =
    rootPaths.length > 0 &&
    rootPaths.every((path) => nodes[path]?.loading && nodes[path]?.children == null);
  const visibleRows = visibleTreeRows(rootPaths.map(rootEntry), nodes);

  return (
    <div className="pane-body">
      {rootPaths.length === 0 ? <p className="placeholder">No folder loaded.</p> : null}
      {loadingRoots ? <p className="placeholder">Loading…</p> : null}
      {rootPaths.length > 0 ? (
        <ul className="tree-list">{renderEntries(rootPaths.map(rootEntry), 0)}</ul>
      ) : null}
    </div>
  );
}
