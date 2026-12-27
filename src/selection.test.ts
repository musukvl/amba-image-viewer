import { describe, expect, it } from "vitest";
import {
  deleteSelectionPaths,
  emptySelection,
  isFolderView,
  nextSelection,
  selectedItems,
  selectionAfterClick,
  selectionAfterContextMenu,
  selectionFromItems,
} from "./selection";
import type { SelectionItem } from "./types";

const folder = "/photos";
const jpeg = (name: string): SelectionItem => ({
  path: `${folder}/${name}`,
  name,
  isDir: false,
  isJpeg: true,
});

describe("destructive UI selection", () => {
  it("right-click delete uses the clicked JPEG, not the open folder", () => {
    const clicked = jpeg("a.jpg");
    const selected = selectionAfterContextMenu({
      item: clicked,
      current: selectionFromItems([jpeg("b.jpg")]),
      stayInFolder: true,
    });
    expect(selectedItems(selected)).toEqual([clicked]);
    expect(deleteSelectionPaths(selectedItems(selected), folder)).toEqual([clicked.path]);
  });

  it("protects the open folder and its ancestors in mixed tree selections", () => {
    const parent = { path: folder, name: "photos", isDir: true, isJpeg: false };
    expect(deleteSelectionPaths([parent, jpeg("a.jpg")], folder + "/trip")).toEqual([
      "/photos/a.jpg",
    ]);
  });

  it("Delete with nothing selected sends no paths", () => {
    expect(deleteSelectionPaths([], folder)).toEqual([]);
  });

  it("Delete never includes the open folder", () => {
    expect(
      deleteSelectionPaths(
        [{ path: folder, name: "photos", isDir: true, isJpeg: false }],
        folder,
      ),
    ).toEqual([]);
  });

  it("Ctrl-click adds the exact JPEG path", () => {
    const first = jpeg("a.jpg");
    const second = jpeg("b.jpg");
    const selected = nextSelection({
      item: second,
      current: [first],
      ordered: [first, second],
      modifiers: { ctrlKey: true, metaKey: false, shiftKey: false },
      lastClickedPath: first.path,
    }).selected;
    expect(selected.map((item) => item.path)).toEqual([first.path, second.path]);
  });
});

describe("explicit selection model", () => {
  it("opening a folder is distinct from selecting items", () => {
    const opened = emptySelection();
    expect(opened).toEqual({ kind: "none" });
    expect(isFolderView(opened)).toBe(true);
  });

  it("empty selection reuses the same item list", () => {
    expect(selectedItems(emptySelection())).toBe(selectedItems(emptySelection()));
  });

  it.each([
    [false, "viewer"],
    [true, "grid"],
  ] as const)("plain click with stayInFolder=%s selects the JPEG in %s", (stayInFolder, view) => {
    const photo = jpeg("a.jpg");
    const next = selectionAfterClick({
      item: photo,
      current: emptySelection(),
      ordered: [photo],
      modifiers: { ctrlKey: false, metaKey: false, shiftKey: false },
      lastClickedPath: null,
      stayInFolder,
    });
    expect(next.selection).toEqual({ kind: "items", items: [photo], view });
    expect(isFolderView(next.selection)).toBe(stayInFolder);
  });

  it("right-click keeps a multi-selection when the clicked photo is already selected", () => {
    const first = jpeg("a.jpg");
    const second = jpeg("b.jpg");
    const current = selectionFromItems([first, second], true);
    const next = selectionAfterContextMenu({
      item: second,
      current,
      stayInFolder: true,
    });
    expect(next).toBe(current);
    expect(selectedItems(next).map((item) => item.path)).toEqual([first.path, second.path]);
  });
});
