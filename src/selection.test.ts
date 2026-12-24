import { describe, expect, it } from "vitest";
import {
  deleteShortcutPaths,
  nextSelection,
  trashPathsForUi,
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
  it("right-click trash uses the clicked JPEG, not the open folder", () => {
    const clicked = jpeg("a.jpg");
    const selected = nextSelection({
      item: clicked,
      current: [],
      ordered: [clicked],
      modifiers: { ctrlKey: false, metaKey: false, shiftKey: false },
      lastClickedPath: null,
    }).selected;
    expect(
      trashPathsForUi({
        selected,
        currentFolder: folder,
        contextPath: clicked.path,
      }),
    ).toEqual([clicked.path]);
  });

  it("Delete with nothing selected sends no paths", () => {
    expect(deleteShortcutPaths([], folder)).toEqual([]);
  });

  it("Delete never includes the open folder", () => {
    expect(
      deleteShortcutPaths(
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

  it("map click selects the exact JPEG path", () => {
    const point = jpeg("geo.jpg");
    const selected = nextSelection({
      item: point,
      current: [],
      ordered: [point],
      modifiers: { ctrlKey: false, metaKey: false, shiftKey: false },
      lastClickedPath: null,
    }).selected;
    expect(selected.map((item) => item.path)).toEqual([point.path]);
  });
});
