import { describe, expect, it } from "vitest";
import {
  aiChatTarget,
  centerMode,
  clipboardSelection,
  fileTreeRoots,
  groupTreeEntries,
  indexFolder,
  inspectorTarget,
  initialSession,
  metadataRevision,
  navigationAfterRename,
  openWithTarget,
  previewFile,
  previewRevision,
  resolveRow,
  selectionForOpen,
  sessionReducer,
  treeRange,
  visibleTreeRows,
} from "./session";
import { commandPath, nextSelection, selectedItems, selectionFromItems } from "./selection";
import { selectionTargets } from "./selectionTargets";
import type { FolderEntry } from "./types";
import type { OpenFolderResult } from "./backend";

function fixture(path = "/photos", stem = "A"): OpenFolderResult {
  const entries: FolderEntry[] = [`${stem}.arw`, `${stem}.jpg`, `${stem}.xmp`, "B.jpg"].map((name) => ({
    name,
    path: path + "/" + name,
    isDir: false,
    isHidden: false,
    isJpeg: name.endsWith(".jpg"),
    modifiedMs: 1,
    createdMs: 0,
    size: 10,
  }));
  const shots = [
    {
      ...entries[0],
      isJpeg: true,
      isPhotoshot: true,
      members: entries.slice(0, 3).map((e) => e.path),
      displayPath: entries[1].path,
    },
    entries[3],
  ];
  return { path, entries, shots, itemCount: 4, shotCount: 2, jpegCount: 2 };
}
const folder = fixture();
const index = indexFolder(folder);
const accept = {
  type: "accept",
  folder,
  showHidden: false,
  generation: 0,
  keep: false,
} as const;
const first = sessionReducer(initialSession, accept);
const sidecar = folder.entries[2];
const card = resolveRow(sidecar, index);
const selected = sessionReducer(first, {
  type: "select",
  selection: selectionFromItems([card]),
  focus: sidecar.path,
});

describe("navigation after rename", () => {
  it.each(["grid", "viewer"] as const)("keeps the focused JPEG in the %s after a shot rename", mode => {
    const before = sessionReducer(first, {
      ...accept, folder: fixture("/photos", "Old"),
      target: { path: "/photos/Old.jpg", mode: mode === "grid" ? "inspect" : "open", scope: "card" },
    });
    const target = navigationAfterRename(before, { kind: "shot", path: "/photos/Old.arw", name: "Old" }, [
      ["/photos/Old.arw", "/photos/A.arw"],
      ["/photos/Old.jpg", "/photos/A.jpg"],
    ]);
    const after = sessionReducer(before, { ...accept, target });
    expect(centerMode(after.selection)).toBe(mode);
    expect(after.focus).toBe("/photos/A.jpg");
    expect(selectedItems(after.selection)[0].rowPath).toBeUndefined();
  });

  it.each([
    ["/photos", "/holiday", "/holiday/day"],
    ["/photos/day", "/photos/holiday", "/photos/holiday"],
  ])("restores the open JPEG after renaming %s via its menu", (path, to, renamed) => {
    const current = fixture("/photos/day");
    const before = sessionReducer(first, { ...accept, folder: current });
    const target = navigationAfterRename(before, {
      kind: "folder", name: path.split("/").pop()!, path, viewerPath: "/photos/day/A.jpg",
    }, [[path, to]]);
    const after = sessionReducer(before, { ...accept, folder: fixture(renamed), target });
    expect(centerMode(after.selection)).toBe("viewer");
    expect(after.focus).toBe(renamed + "/A.jpg");
  });

  it.each(["inspect", "open"] as const)("preserves %s mode on a direct folder rename", mode => {
    const before = sessionReducer(first, { ...accept, target: { path: "/photos/B.jpg", mode } });
    const target = navigationAfterRename(before, { kind: "folder", name: "photos", path: "/photos" },
      [["/photos", "/new"]]);
    const after = sessionReducer(before, { ...accept, folder: fixture("/new"), target });
    expect(centerMode(after.selection)).toBe(centerMode(before.selection));
    expect(after.focus).toBe("/new/B.jpg");
  });
});

describe("folder session", () => {
  it.each([
    { local: ["C:\\", "X:\\"], current: "C:\\Photos" },
    { local: ["/"], current: "/home/user/Photos" },
    { local: ["/"], current: "/Users/user/Photos" },
  ])("keeps local and network roots together at $current", ({ local, current }) => {
    const servers = ["smb://nas", "smb://archive"];
    const paths = (hosts: string[], folder: string) =>
      fileTreeRoots(local, hosts, folder, "", []).map((r) => r.path);
    expect(paths(servers, current)).toEqual([...local, ...servers]);
    expect(paths(servers, "smb://NAS/album")).toEqual([
      ...local, "smb://NAS", "smb://archive",
    ]);
    expect(paths([], "smb://nas/album")).toEqual([...local, "smb://nas"]);
  });
  it("keeps the active OneDrive account as a root while discovery is pending", () => {
    const path = "/run/user/5/gvfs/onedrive:host=example.com,user=user";
    const current = path + "/OneDrive/Фото";
    const account = { path, name: "OneDrive — user@example.com" };
    expect(fileTreeRoots(["/"], [], current, "", [])[1]).toEqual({ path, name: "OneDrive", kind: "cloud" });
    expect(fileTreeRoots(["/"], [], current, "", [account]).slice(1)).toEqual([{ ...account, kind: "cloud" }]);
  });

  it("puts Home first, then disks and attached devices, then network hosts", () => {
    const storage = [
      { name: "Pixel", path: "device://123" },
      { name: "Camera", path: "/Volumes/Camera" },
    ];
    const roots = fileTreeRoots(["/"], ["smb://nas"], "/Users/test", "/Users/test", storage);
    expect(roots.map((root) => root.name)).toEqual(["Home", "File System", "Pixel", "Camera", "nas"]);
    expect(roots.map((root) => root.kind)).toEqual(["home", "drive", "phone", "storage", "server"]);
  });

  it("keeps the camera view distinct and inspects a focused preview's own EXIF", () => {
    const data = fixture();
    const [raw, camera, xmp] = data.entries;
    const processed = { ...camera, name: "A.arw.jpg", path: "/photos/A.arw.jpg" };
    data.entries.push(processed);
    const shot = {
      ...data.shots[0], name: "A", isArw: true, displayPath: processed.path,
      members: [raw.path, processed.path, camera.path, xmp.path],
    };
    const index = indexFolder({ ...data, shots: [camera, shot] });
    expect(previewFile(shot, index)).toBe(processed);
    expect(previewFile(camera, index)).toBe(camera);
    expect(openWithTarget(shot, undefined, index)).toBe(processed);
    expect(openWithTarget(camera, undefined, index)).toBe(camera);
    expect(openWithTarget(shot, shot.path, index)).toBe(raw);
    expect(openWithTarget(shot, processed.path, index)).toBe(processed);
    expect(openWithTarget(shot, xmp.path, index)).toBe(xmp);
    expect(resolveRow(camera, index).path).toBe(camera.path);
    expect(resolveRow(processed, index).path).toBe(raw.path);
    expect(inspectorTarget(shot, processed.path, index)).toBe(processed);
    expect(inspectorTarget(shot, xmp.path, index)).toBe(shot);
    expect(inspectorTarget(shot, raw.path, index)).toBe(shot);
  });
  it("only offers Open with for one accessible filesystem file", () => {
    const data = fixture("device://phone/DCIM");
    const device = indexFolder(data);
    expect(openWithTarget(data.shots[0], undefined, device)).toBeNull();
    expect(openWithTarget(null, undefined, index)).toBeNull();
    expect(openWithTarget({ ...card, isDir: true }, undefined, index)).toBeNull();
    expect(openWithTarget(card, "/photos/missing.jpg", index)).toBeNull();
    const smb = fixture("smb://nas/photo/New%20York");
    expect(openWithTarget(smb.shots[0], undefined, indexFolder(smb))?.path)
      .toBe("smb://nas/photo/New%20York/A.jpg");
  });
  it("uses the displayed image or explicit tree member for AI chat", () => {
    const other = folder.entries[3];
    expect(aiChatTarget([card], undefined, index)?.files).toEqual(["/photos/A.jpg"]);
    expect(aiChatTarget([card], sidecar.path, index)?.files).toEqual([sidecar.path]);
    expect(aiChatTarget([card, other], sidecar.path, index)).toEqual({
      folder: null, files: [sidecar.path, other.path],
    });
    expect(aiChatTarget(folder.shots, undefined, index)?.files).toEqual(["/photos/A.jpg", other.path]);
  });
  it("combines a workspace with selected physical files and previews in any order", () => {
    const dir = { ...card, rowPath: undefined, path: "/photos/album", isDir: true };
    const other = folder.shots[1];
    const expected = { folder: dir.path, files: [sidecar.path, other.path] };
    expect(aiChatTarget([dir, card, other], undefined, index)).toEqual(expected);
    expect(aiChatTarget([card, other, dir], other.path, index)).toEqual(expected);
    expect(aiChatTarget([dir, ...folder.shots], undefined, index)?.files).toEqual(["/photos/A.jpg", other.path]);
  });
  it("requires a complete AI selection with at most one filesystem folder", () => {
    const dir = { ...card, rowPath: undefined, path: "/photos", isDir: true };
    expect(aiChatTarget([dir], undefined, index)).toEqual({ folder: dir.path, files: [] });
    for (const path of ["device://phone", "smb://nas", "onedrive://account/Photos"]) {
      expect(aiChatTarget([{ ...dir, path }], undefined, index)).toBeNull();
      expect(aiChatTarget([card, { ...dir, path }], undefined, index)).toBeNull();
    }
    expect(aiChatTarget([], undefined, index)).toBeNull();
    expect(aiChatTarget([dir, card, { ...dir, path: "/other" }], undefined, index)).toBeNull();
    expect(aiChatTarget([dir, card, { ...card, rowPath: "/photos/missing" }], undefined, index)).toBeNull();
  });
  it("groups real files once in shot order and skips collapsed children in ranges", () => {
    const data = fixture();
    const [raw, camera, xmp, other] = data.entries;
    const processed = { ...camera, name: "A.arw.jpg", path: "/photos/A.arw.jpg" };
    const directory = { ...other, path: "/photos/A", name: "A", isDir: true, isJpeg: false };
    const members = [raw, processed, camera, xmp];
    const shot = {
      ...data.shots[0], name: "A", isArw: true, displayPath: processed.path,
      members: members.map((entry) => entry.path),
    };
    const entries = [...data.entries, directory, processed];
    const shots = [camera, shot, other];
    const groups = groupTreeEntries(entries, shots);
    expect(groups).toEqual([other, directory, {
      path: raw.path, isDir: false, name: "A", preview: processed, shotFiles: members,
    }]);
    expect(visibleTreeRows(groups, {}).map((row) => row.path)).toEqual([other.path, directory.path]);
    const expanded = visibleTreeRows(groups, {}, new Set([raw.path]));
    expect(expanded.map((row) => row.path)).toEqual([other.path, directory.path, ...shot.members]);
    const index = indexFolder({ ...data, entries, shots });
    expect(treeRange(expanded, raw.path, xmp.path, index)?.map(commandPath))
      .toEqual(shot.members);
  });
  it("shows dotted artifacts once without redirecting their selections to the RAW", () => {
    const data = fixture();
    const [raw, jpeg] = data.entries;
    const edit = { ...jpeg, name: "A.small.JPG", path: "/photos/A.small.JPG", isRendering: true };
    const note = { ...raw, name: "A.md", path: "/photos/A.md" };
    const shot = {
      ...data.shots[0], name: "A", isArw: true, displayPath: null,
      members: [raw.path], artifacts: [edit.path, note.path],
    };
    const entries = [note, edit, raw];
    const shots = [edit, shot];
    const index = indexFolder({ ...data, entries, shots });
    expect(groupTreeEntries(entries, shots)).toEqual([{
      name: "A", path: raw.path, isDir: false, preview: raw, shotFiles: [raw, edit, note],
    }]);
    expect(previewFile(shot, index)).toBe(raw);
    expect(previewFile(edit, index)).toBe(edit);
    expect(resolveRow(edit, index).path).toBe(edit.path);
    expect(resolveRow(note, index)).toMatchObject({ path: note.path, isJpeg: false });
  });
  it("nests settings under the matching JPEG only for unambiguous pairs", () => {
    const [raw] = folder.entries;
    const file = (name: string) => ({
      ...raw, path: "/photos/" + name, name, isJpeg: /\.jpe?g$/i.test(name),
    });
    const jpg = file("A.crop.jpg"), printJpg = file("A.detail.print.JPG");
    const recipe = file("A.crop.amba"), print = file("A.detail.print.AMBA");
    const loose = file("A.crop1.amba"), other = file("A.crop1.jpeg");
    const ambiguous = [file("A.web.amba"), file("A.web.jpg"), file("A.web.JPG")];
    const files = [print, jpg, printJpg, loose, other, recipe, ...ambiguous];
    const shot = { ...folder.shots[0], members: [raw.path], artifacts: files.map(f => f.path) };
    const data = { ...folder, entries: [raw, ...files], shots: [shot] };
    const groups = groupTreeEntries(data.entries, data.shots);
    const selection = [jpg, recipe, loose, ...ambiguous].map(item => resolveRow(item, indexFolder(data)));
    expect(clipboardSelection(selection, data, "shots")).toEqual({
      sources: [jpg, loose, ...ambiguous].map(item => item.path),
      children: { [jpg.path]: [recipe.path] },
    });
    expect(clipboardSelection(selection, data, "folders")).toEqual({
      sources: selection.map(commandPath), children: {},
    });
    const rows = (folded: string[] = []) => visibleTreeRows(groups, {}, new Set([raw.path]), new Set(folded))
      .map(row => row.path);
    const ordered = [raw, jpg, recipe, printJpg, print, loose, other, ...ambiguous];
    expect(rows()).toEqual(ordered.map(file => file.path));
    expect(rows([recipe.path])).toEqual(ordered.filter(file => file !== recipe).map(file => file.path));
    expect(visibleTreeRows([raw, ...files], {}).map(row => row.path)).toEqual([raw, ...files].map(f => f.path));
  });
  it("keeps single files flat and never invents missing companions", () => {
    const data = fixture();
    const [raw, , , other] = data.entries;
    expect(groupTreeEntries([raw, other], data.shots)).toEqual([raw, other]);
    expect(previewFile(data.shots[0], indexFolder({ ...data, entries: [raw] })))
      .toBe(raw);
  });
  it("tracks physical focus separately from the active photoshot", () => {
    expect(selected.focus).toBe(sidecar.path);
    expect(selectedItems(selected.selection)[0].path).toBe(folder.shots[0].path);
    expect(centerMode(selected.selection)).toBe("viewer");
    expect(centerMode(selectionFromItems([card], true))).toBe("grid");
  });
  it("accepts a different branch and its physical target in one step", () => {
    const folder = fixture("/new");
    const path = folder.entries[2].path;
    const inspect = sessionReducer(selected, {
      ...accept,
      folder,
      target: { path, mode: "inspect" },
    });
    expect(inspect.focus).toBe(path);
    expect(inspect.anchor).toBe(path);
    expect(centerMode(inspect.selection)).toBe("grid");
    expect(selectedItems(inspect.selection)[0].path).toBe("/new/A.arw");
    const opened = sessionReducer(selected, {
      ...accept,
      folder,
      target: { path, mode: "open" },
    });
    expect(centerMode(opened.selection)).toBe("viewer");
    const gone = sessionReducer(selected, {
      ...accept,
      folder,
      target: { path: "/new/missing.jpg", mode: "open" },
    });
    expect(gone.focus).toBeNull();
    expect(selectedItems(gone.selection)).toHaveLength(0);
  });
  it("keeps physical tree ranges in the order displayed", () => {
    const rows = [...folder.entries].reverse();
    expect(treeRange(rows, rows[0].path, rows[3].path, index)?.map(commandPath)).toEqual(
      rows.map(row => row.path),
    );
    const nested = visibleTreeRows(
      [
        {
          name: "photos",
          path: "/photos",
          isDir: true,
          isHidden: false,
          isJpeg: false,
          modifiedMs: 1,
          createdMs: 0,
          size: 0,
        },
      ],
      {
        "/photos": { expanded: true, children: folder.entries },
        "/photos/skip": { expanded: false, children: folder.entries },
      },
    );
    expect(nested.map((row) => row.name)).toEqual(["photos", "A.arw", "A.jpg", "A.xmp", "B.jpg"]);
    expect(treeRange(nested, "/photos/A.xmp", "/photos/B.jpg", index)?.map((row) => row.name)).toEqual(
      ["A.arw", "B.jpg"],
    );
  });
  it("drops superseded replies and clears focus and range anchor when navigating", () => {
    const loading = sessionReducer(selected, { type: "request", generation: 2 });
    const next = sessionReducer(loading, {
      ...accept,
      generation: 2,
      folder: fixture("/new"),
    });
    expect(next.focus).toBeNull();
    expect(next.anchor).toBeNull();
    expect(selectedItems(next.selection)).toHaveLength(0);
    expect(sessionReducer(next, { ...accept, generation: 1 })).toBe(next);
  });
  it("reconciles from the new snapshot and drops missing selections", () => {
    const fresh = fixture();
    fresh.shots[0].name = "New label";
    const refreshed = sessionReducer(selected, { ...accept, folder: fresh, keep: true });
    expect(selectedItems(refreshed.selection)[0].name).toBe("New label");
    expect(centerMode(refreshed.selection)).toBe("viewer");
    const empty = sessionReducer(refreshed, {
      ...accept,
      folder: { ...fixture(), shots: [], entries: [] },
      keep: true,
    });
    expect(centerMode(empty.selection)).toBe("grid");
    expect(empty.focus).toBeNull();
    expect(empty.revision).toBeGreaterThan(refreshed.revision);
  });
  it("invalidates pixels for the companion JPEG, independently of other files and sidecars", () => {
    const fresh = fixture();
    const updated = indexFolder(fresh);
    const id = previewRevision(folder.shots[0], index);
    fresh.entries[3].modifiedMs = 2;
    fresh.entries[2].modifiedMs = 2;
    expect(previewRevision(fresh.shots[0], updated)).toBe(id);
    expect(metadataRevision(card, updated)).not.toBe(metadataRevision(card, index));
    fresh.entries[1].modifiedMs = 2;
    expect(previewRevision(fresh.shots[0], updated)).not.toBe(id);
  });
  it("refreshes the camera JPEG summary on root XMP changes without changing file ownership", () => {
    const fresh = fixture();
    const camera = fresh.entries[1];
    const root = fresh.entries[2];
    fresh.shots.push({ ...camera, members: [camera.path], metadataSidecars: [root.path] });
    const updated = indexFolder(fresh);
    const before = metadataRevision(camera, updated);
    root.modifiedMs = 2;
    expect(metadataRevision(camera, updated)).not.toBe(before);
    expect(updated.cards.get(camera.path)?.members).toEqual([camera.path]);
  });
});

it("keeps tree file commands separate from grid and viewer commands across refresh", async () => {
  const { renameSelection, toSelection } = await import("./session");
  const raw = folder.entries[0];
  const row = resolveRow(sidecar, index);
  expect(selectionTargets(selected.selection, index, selected.focus, folder.path).filePaths).toEqual([sidecar.path]);
  expect(renameSelection(row, index).kind).toBe("file");
  expect(renameSelection(toSelection(row), index).kind).toBe("shot");
  expect(openWithTarget(row, row.rowPath, index)).toBe(sidecar);
  const refreshed = sessionReducer(selected, { ...accept, keep: true });
  expect(selectedItems(refreshed.selection)[0].rowPath).toBe(sidecar.path);
  const embedded = { ...folder.shots[0], displayPath: null, isArw: true };
  const rawOnly = indexFolder({ ...folder, entries: [raw], shots: [embedded] });
  expect(previewFile(embedded, rawOnly).name).toBe(raw.name);
  expect(openWithTarget(embedded, undefined, rawOnly)).toBe(raw);
});

it("opens the physical sidecar as text while the gallery card still previews the JPEG", () => {
  const [raw, jpeg] = folder.entries;
  for (const scope of ["row", "card"] as const) {
    const entry = selectionForOpen(sidecar, index, scope);
    const targets = selectionTargets(selectionFromItems([entry]), index, sidecar.path, folder.path);
    expect(targets.filePaths).toEqual([scope === "row" ? sidecar.path : raw.path]);
    expect(targets.positionPaths).toEqual(scope === "row" ? [] : [raw.path]);
    expect(targets.treePaths).toEqual(new Set([sidecar.path]));
    expect(targets.cardPaths).toEqual(new Set([raw.path]));
    expect(targets.preview).toBe(scope === "row" ? sidecar : jpeg);
    expect(targets.textFile).toBe(scope === "row" ? sidecar : null);
  }
});

it("preserves each physical row in a multi-selection and protects ancestors", () => {
  const other = folder.entries[3];
  const parent = { ...other, path: "/", isDir: true, isJpeg: false };
  const items = [parent, sidecar, other].map(item => resolveRow(item, index));
  const targets = selectionTargets(selectionFromItems(items), index, other.path, folder.path);
  expect(targets.primary).toBeNull();
  expect(targets.preview).toBeNull();
  expect(targets.filePaths).toEqual([sidecar.path, other.path]);
  expect(targets.treePaths).toEqual(new Set(["/", sidecar.path, other.path]));
});

it("keeps physical rows from the same shot separate through Ctrl, Shift and refresh", () => {
  const [raw, jpeg] = folder.entries;
  const range = treeRange(folder.entries, jpeg.path, sidecar.path, index)!;
  const { selected: rows } = nextSelection({
    item: resolveRow(sidecar, index), current: [resolveRow(jpeg, index)], ordered: [],
    modifiers: { ctrlKey: true, shiftKey: false, metaKey: false }, lastClickedPath: jpeg.path,
  });
  expect(rows).toEqual(range);
  const state = sessionReducer(first, { type: "select", selection: selectionFromItems(rows) });
  const refreshed = sessionReducer(state, { ...accept, keep: true });
  expect(clipboardSelection(selectedItems(refreshed.selection), folder, "shots")).toEqual({
    sources: [jpeg.path, sidecar.path], children: {},
  });
  expect(clipboardSelection([resolveRow(raw, index)], folder, "shots").children).toEqual({});
});

it("keeps the logical shot after a shot rename", () => {
  const renamed = sessionReducer(selected, {
    ...accept, target: { path: sidecar.path, mode: "inspect", scope: "card" },
  });
  expect(renamed.focus).toBe(sidecar.path);
  expect(clipboardSelection(selectedItems(renamed.selection), folder, "shots")).toEqual({
    sources: [folder.entries[0].path], children: { [folder.entries[0].path]: [folder.entries[1].path, sidecar.path] },
  });
  expect(centerMode(renamed.selection)).toBe("grid");
});

it("opens a standalone image from the tree or launch path without enabling GPS writes", () => {
  const png = { ...folder.entries[3], name: "A.PnG", path: "/photos/A.PnG", isJpeg: false };
  const mixed = { ...folder, entries: [...folder.entries, png], shots: [...folder.shots, png] };
  for (const mode of ["open", "launch"] as const) {
    const state = sessionReducer(initialSession, {
      ...accept, folder: mixed, target: { path: png.path, mode, scope: "row" },
    });
    expect(centerMode(state.selection)).toBe("viewer");
    const targets = selectionTargets(state.selection, state.index, state.focus, mixed.path);
    expect(targets.preview).toBe(png);
    expect(targets.positionPaths).toEqual([]);
    expect(targets.filePaths).toEqual([png.path]);
  }
  expect(centerMode(selectionFromItems([{ ...png, isDir: true }]))).toBe("grid");
});

it("opens text files directly on launch, including a paired XMP and files with no gallery card", () => {
  for (const name of ["A.xmp", "A.detail.print.AMBA", "notes.txt", "notes.md", "unknown.bin"]) {
    const file = name === sidecar.name ? sidecar : { ...sidecar, name, path: "/photos/" + name };
    const state = sessionReducer(initialSession, {
      ...accept, folder: file === sidecar ? folder : { ...folder, entries: [...folder.entries, file] },
      target: { path: file.path, mode: "launch" },
    });
    const targets = selectionTargets(state.selection, state.index, state.focus, folder.path);
    const supported = name !== "unknown.bin";
    expect(centerMode(state.selection)).toBe(supported ? "viewer" : "grid");
    expect(targets.textFile).toBe(supported ? file : null);
    expect(targets.positionPaths).toEqual([]);
    expect(targets.filePaths).toEqual([file.path]);
  }
});
