import { isFolderAncestor, locationKey, pathsEqual, rebasePath } from "./format";
import { actionsFor, devicePath, oneDriveRoot } from "./storage";
import type { AiChatTarget, OpenFolderResult } from "./backend";
import {
  commandPath,
  isViewable,
  emptySelection,
  isFolderView,
  selectedItems,
  selectionFromItems,
  type SelectionState,
} from "./selection";
import type { PhysicalEntry, PreviewCard, Photoshot, FolderEntry, RenameTarget, SelectionItem, StorageLocation, TreeLocation } from "./types";

export function toSelection({ path, name, isDir, isJpeg }: SelectionItem): SelectionItem {
  return { path, name, isDir, isJpeg };
}

// Rust decides membership. Keep physical identities for focus and logical identities for commands.
export function indexFolder(folder: OpenFolderResult) {
  const files = new Map<string, PhysicalEntry>(folder.entries.map((e) => [e.path, e]));
  const shots = new Map<string, Photoshot>();
  const owners = new Map<string, Photoshot>();
  for (const card of folder.shots) {
    const primary = files.get(card.path);
    if (!card.isPhotoshot || !primary) continue;
    const members = (card.members ?? []).flatMap(path => files.get(path) ?? []);
    const shot = { primary, members };
    shots.set(card.path, shot);
    for (const member of members) owners.set(member.path, shot);
  }
  const cards = new Map<string, PreviewCard>();
  for (const card of folder.shots) {
    const source = files.get(card.displayPath ?? card.path) ?? files.get(card.path);
    if (source) cards.set(card.path, { ...card, source, shot: owners.get(card.path) ?? null });
  }
  // An independent card always wins over a membership link, in either listing order.
  for (const [path, owner] of owners) {
    const card = cards.get(owner.primary.path);
    if (card && !cards.has(path)) cards.set(path, card);
  }
  return { files, cards, shots, location: folder.location };
}

export type FolderIndex = ReturnType<typeof indexFolder>;

export function previewFile(card: FolderEntry, index: FolderIndex) {
  return index.cards.get(card.path)?.source ?? index.files.get(card.path) ?? card;
}

// A tree row identifies the original file. Grid and viewer actions follow the preview.
export function openWithTarget(
  primary: SelectionItem | null, treePath: string | undefined, index: FolderIndex,
) {
  if (!primary || primary.isDir) return null;
  const card = index.cards.get(primary.path);
  const path = treePath ?? card?.displayPath ?? primary.path;
  const file = index.files.get(path);
  return file && !file.isDir && actionsFor(path,index.location,index).openWith ? file : null;
}

export function aiChatTarget(
  selected: SelectionItem[], treePath: string | undefined, index: FolderIndex,
): AiChatTarget | null {
  if (!selected.length) return null;
  let folder: string | null = null;
  const files: string[] = [];
  for (const item of selected) {
    if (item.isDir) {
      // Both chat applications take one workspace, independent of file order.
      if (folder || !actionsFor(item.path, index.location, index).create) return null;
      folder = item.path;
      continue;
    }
    // A viewer context menu follows the displayed preview, even after a tree click.
    const row = selected.length === 1 ? treePath : item.rowPath;
    const file = openWithTarget(item, row, index);
    if (!file) return null;
    files.push(file.path);
  }
  return { folder, files };
}

type TreeFile = FolderEntry & { exportSettings?: FolderEntry };

export type TreeEntry = TreeFile | {
  path: string;
  name: string;
  isDir: false;
  preview: FolderEntry;
  shotFiles: TreeFile[];
};

// Keep the JPEG's position in the shot and show its settings immediately below it.
// The tree doesn't need to read the recipes or change the shot's file membership.
function groupExports(files: FolderEntry[]): TreeFile[] {
  if (!files.some(file => /\.amba$/i.test(file.name))) return files;
  const pairs = new Map<string, { recipe?: FolderEntry; jpeg?: FolderEntry; ambiguous?: boolean }>();
  for (const file of files) {
    const match = /\.(amba|jpg)$/i.exec(file.name);
    if (!match) continue;
    const stem = file.name.slice(0, match.index);
    const pair = pairs.get(stem) ?? {};
    const kind = match[1].toLowerCase() === "amba" ? "recipe" : "jpeg";
    if (pair[kind]) pair.ambiguous = true;
    pair[kind] = file;
    pairs.set(stem, pair);
  }
  const nested = new Map<FolderEntry, TreeFile>();
  const recipes = new Set<FolderEntry>();
  for (const { recipe, jpeg, ambiguous } of pairs.values()) {
    if (!recipe || !jpeg || ambiguous) continue;
    nested.set(jpeg, { ...jpeg, exportSettings: recipe });
    recipes.add(recipe);
  }
  return files.filter(file => !recipes.has(file)).map(file => nested.get(file) ?? file);
}

function shotName(shot: FolderEntry) {
  return shot.isArw ? shot.name : shot.name.replace(/(?:\.arw)?\.jpe?g$/i, "");
}

function hasGroupedFiles(shot: FolderEntry) {
  return (shot.members?.length ?? 0) + (shot.artifacts?.length ?? 0) > 1;
}

export function renameSelection(item: SelectionItem, index: FolderIndex): RenameTarget {
  const row = item.rowPath && index.files.get(item.rowPath);
  if (row) return { kind: row.isDir ? "folder" : "file", name: row.name, path: row.path };
  const card = index.cards.get(item.path);
  if (card?.isPhotoshot && (card.isArw || hasGroupedFiles(card))) {
    return { kind: "shot", name: shotName(card), path: card.path };
  }
  return { kind: item.isDir ? "folder" : "file", name: item.name, path: item.path };
}

// The heading shares its path with the primary file. A physical row also has rowPath.
export function groupTreeEntries(entries: FolderEntry[], shots: FolderEntry[]): TreeEntry[] {
  const remaining = new Map(entries.map((entry) => [entry.path, entry]));
  const groups: TreeEntry[] = [];
  for (const shot of shots) {
    if (!shot.isPhotoshot || !hasGroupedFiles(shot)) continue;
    const shotFiles = [...(shot.members ?? []), ...(shot.artifacts ?? [])]
      .map((path) => remaining.get(path))
      .filter((entry): entry is FolderEntry => !!entry && !entry.isDir);
    if (shotFiles.length < 2) continue;
    const preview = remaining.get(shot.displayPath ?? shot.path) ?? shot;
    for (const file of shotFiles) remaining.delete(file.path);
    groups.push({
      path: shot.path,
      name: shotName(shot),
      isDir: false,
      preview,
      shotFiles: groupExports(shotFiles),
    });
  }
  return groups.length ? [...remaining.values(), ...groups] : entries;
}

// Snapshot the same hierarchy as the tree, including collapsed children.
// Keep roots separate so a conflict or a retry applies to the whole selection unit.
export function clipboardSelection(items: SelectionItem[], folder: OpenFolderResult, view: "shots" | "folders") {
  const sources = items.map(commandPath);
  const children: Record<string, string[]> = {};
  const selected = new Set(sources);
  const headings = new Set(items.filter(item => !item.rowPath).map(item => item.path));
  if (view === "shots" || headings.size) {
    for (const entry of groupTreeEntries(folder.entries, folder.shots)) {
      if (!("shotFiles" in entry)) continue;
      if (headings.has(entry.path)) {
        children[entry.path] = entry.shotFiles.flatMap(file =>
          file.exportSettings ? [file.path, file.exportSettings.path] : [file.path],
        ).filter(path => path !== entry.path);
      } else if (view === "shots") {
        for (const file of entry.shotFiles) {
          if (file.exportSettings && selected.has(file.path)) children[file.path] = [file.exportSettings.path];
        }
      }
    }
  }
  const covered = new Set(Object.values(children).flat());
  return { sources: sources.filter(path => !covered.has(path)), children };
}

export function resolveRow(row: SelectionItem, index: FolderIndex) {
  return { ...toSelection(index.cards.get(row.path) ?? index.files.get(row.path) ?? row), rowPath: row.path };
}

export type SelectionScope = "row" | "card";

export function selectionForOpen(item: SelectionItem, index: FolderIndex, scope: SelectionScope) {
  const resolved = resolveRow(item, index);
  return scope === "row" ? resolved : toSelection(resolved);
}

export function inspectorTarget(item: SelectionItem, focus: string | null, index: FolderIndex) {
  const card = index.cards.get(item.path);
  if (focus && card?.isArw && card.displayPath === focus) {
    return index.files.get(focus) ?? item;
  }
  return item;
}

// Keep the active server in the tree even when discovery misses it or returns
// a different case. Its path must match the keys used by the current listing.
export function fileTreeRoots(
  local: string[], servers: string[], current: string, home: string, storage: StorageLocation[],
) {
  const roots = new Map<string, TreeLocation>();
  const add = (root: TreeLocation) => {
    const key = locationKey(root.path);
    if (!roots.has(key)) roots.set(key, root);
  };
  if (home) add({ name: "Home", path: home, kind: "home" });
  for (const path of local) {
    add({ name: path === "/" ? "File System" : path, path, kind: "drive" });
  }
  for (const item of storage) {
    const phone = devicePath(item.path);
    add({ ...item, kind: phone ? "phone" : oneDriveRoot(item.path) ? "cloud" : "storage" });
  }
  // Discovery can finish after the first folder opens. Keep the tree from
  // walking through /run/user/.../gvfs while the account list is pending.
  const cloud = oneDriveRoot(current);
  if (cloud) add({ name: "OneDrive", path: cloud, kind: "cloud" });
  const active = current.match(/^smb:\/\/[^/]+/i)?.[0];
  for (const server of active ? [...servers, active] : servers) {
    const path = server.toLowerCase() === active?.toLowerCase() ? active : server;
    add({ name: path.slice(6), path, kind: "server" });
  }
  return [...roots.values()];
}

export function visibleTreeRows(
  roots: TreeEntry[],
  nodes: Record<string, { expanded: boolean; children: TreeEntry[] | null }>,
  expandedShots: ReadonlySet<string> = new Set(),
  foldedExports: ReadonlySet<string> = new Set(),
): SelectionItem[] {
  const rows: SelectionItem[] = [];
  const walk = (entries: TreeEntry[]) => {
    for (const entry of entries) {
      if ("shotFiles" in entry) {
        if (expandedShots.has(entry.path)) walk(entry.shotFiles);
        continue;
      }
      rows.push(toSelection(entry));
      if (entry.exportSettings && !foldedExports.has(entry.exportSettings.path)) {
        rows.push(toSelection(entry.exportSettings));
      }
      const node = nodes[entry.path];
      if (entry.isDir && node?.expanded && node.children) walk(node.children);
    }
  };
  walk(roots);
  return rows;
}

export function treeRange(
  rows: SelectionItem[],
  anchor: string | null,
  end: string,
  index: FolderIndex,
) {
  const start = rows.findIndex((row) => row.path === anchor);
  const last = rows.findIndex((row) => row.path === end);
  if (start < 0 || last < 0) return null;
  // Multiple physical rows may share a gallery card without selecting its other children.
  return rows
    .slice(Math.min(start, last), Math.max(start, last) + 1)
    .map(row => resolveRow(row, index));
}

export function previewRevision(card: FolderEntry, index: FolderIndex) {
  const source = previewFile(card, index);
  const deviceRevision = index.location?.provider === "portable" ? index.location.revision : null;
  return JSON.stringify([source.path, source.modifiedMs, source.size, deviceRevision]);
}

export function metadataRevision(item: SelectionItem, index: FolderIndex) {
  const card = index.cards.get(item.path);
  const paths = new Set(card?.members?.length ? card.members : [item.path]);
  for (const path of card?.metadataSidecars ?? []) paths.add(path);
  return JSON.stringify(
    Array.from(paths, (path) => {
      const file = index.files.get(path);
      return [path, file?.modifiedMs, file?.size, index.location?.provider === "portable" ? index.location.revision : null];
    }),
  );
}

const emptyFolder: OpenFolderResult = {
  path: "",
  entries: [],
  shots: [],
  itemCount: 0,
  shotCount: 0,
  jpegCount: 0,
};
export const initialSession = {
  folder: emptyFolder,
  index: indexFolder(emptyFolder),
  selection: emptySelection(),
  generation: 0,
  revision: 0,
  showHidden: false,
  anchor: null as string | null,
  focus: null as string | null,
};

type Session = typeof initialSession;
export type NavigationTarget = { path: string; mode: "inspect" | "open" | "launch"; scope?: SelectionScope };

export function navigationAfterRename(
  { selection, focus, folder }: Session,
  target: RenameTarget,
  changes: [string, string][],
): NavigationTarget | undefined {
  const [from, to] = changes[0];
  const mode = isFolderView(selection) ? "inspect" : "open";
  if (target.kind === "folder" && isFolderAncestor(from, folder.path)) {
    const path = target.viewerPath ?? focus;
    if (!path || pathsEqual(path, folder.path)) return undefined;
    return { path: rebasePath(path, from, to), mode: target.viewerPath ? "open" : mode };
  }
  return {
    path: changes.find(([old]) => old === focus)?.[1] ?? to,
    mode,
    scope: target.kind === "shot" ? "card" : "row",
  };
}

export type SessionAction =
  | { type: "request"; generation: number }
  | {
      type: "accept";
      generation: number;
      folder: OpenFolderResult;
      target?: NavigationTarget;
      keep: boolean;
      showHidden: boolean;
    }
  | {
      type: "select";
      selection: SelectionState;
      focus?: string | null;
      anchor?: string | null;
    };

export function sessionReducer(state: Session, action: SessionAction): Session {
  if (action.type === "request") return { ...state, generation: action.generation };
  if (action.type === "select") {
    const path = selectedItems(action.selection)[0]?.path ?? null;
    const focus = action.focus === undefined ? path : action.focus;
    return {
      ...state,
      selection: action.selection,
      focus,
      anchor: action.anchor === undefined ? focus : action.anchor,
    };
  }
  if (action.generation !== state.generation) return state;
  const { folder, showHidden } = action;
  const index = indexFolder(folder);
  const keep = action.keep && pathsEqual(state.folder.path, folder.path);
  const lookup = (path: string | null) =>
    path && (index.cards.has(path) || index.files.has(path)) ? path : null;
  const remaining = new Map<string, SelectionItem>();
  if (keep) {
    for (const old of selectedItems(state.selection)) {
      const fresh = old.rowPath
        ? index.files.get(old.rowPath)
        : index.cards.get(old.path) ?? index.files.get(old.path);
      if (fresh) {
        const item = old.rowPath ? resolveRow(fresh, index) : toSelection(fresh);
        remaining.set(commandPath(item), item);
      }
    }
  }
  // A file in a different tree branch is resolved only against its newly opened parent.
  const target = action.target;
  const row = target && index.files.get(target.path);
  const inspect = target?.mode === "inspect" ||
    (target?.mode === "launch" && row && !isViewable(row) && !row.isArw);
  const scope = target?.scope ?? (inspect || target?.mode === "launch" ? "row" : "card");
  const selection = row
    ? selectionFromItems([selectionForOpen(row, index, scope)], inspect)
    : selectionFromItems([...remaining.values()], isFolderView(state.selection));
  return {
    ...state,
    folder,
    index,
    showHidden,
    revision: state.revision + 1,
    selection,
    focus: row?.path ?? (keep ? lookup(state.focus) : null),
    anchor: row?.path ?? (keep ? lookup(state.anchor) : null),
  };
}

export function centerMode(selection: SelectionState) {
  return isFolderView(selection) ? "grid" : "viewer";
}
