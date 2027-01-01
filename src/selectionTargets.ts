import { actionablePaths, commandPath, isFolderView, selectedItems, textFormat, type SelectionState } from "./selection";
import { inspectorTarget, type FolderIndex } from "./session";

// Derive all panes and commands from the same folder snapshot. The displayed
// image, the selected card and the file under a tree command can all differ.
export function selectionTargets(
  selection: SelectionState,
  index: FolderIndex,
  focus: string | null,
  currentFolder: string,
) {
  const selected = selectedItems(selection);
  const primary = selected.length === 1 ? selected[0] : null;
  // A paired XMP still selects its shot in the grid, but opening the physical
  // row must display the sidecar itself and direct actions to that file.
  const opened = primary && !isFolderView(selection) ? index.files.get(commandPath(primary)) : null;
  const textFile = opened && !opened.isDir && textFormat(opened.name) ? opened : null;
  const card = primary && !textFile ? index.cards.get(primary.path) : undefined;
  const focusedCard = focus ? index.cards.get(focus) : undefined;
  const inspector = primary && !primary.isDir ? inspectorTarget(primary, focus, index) : null;
  const treePaths = new Set(selected.map(item =>
    item.rowPath ?? (focus && focusedCard?.path === item.path ? focus : item.path),
  ));
  const commandPaths = selected.map(commandPath);

  return {
    selected, primary, card, textFile, inspector: textFile ?? inspector, treePaths,
    shotPaths: new Set(selected.filter(item => !item.rowPath && index.shots.has(item.path)).map(item => item.path)),
    commandPaths,
    filePaths: actionablePaths(commandPaths, currentFolder),
    preview: textFile ?? card?.source ?? null,
    cardPaths: new Set(selected.map(item => item.path)),
    // The backend expands position edits to the shot's writable companions.
    positionPaths: textFile ? [] : selected.filter(item => item.isJpeg).map(item => item.path),
  };
}

export type SelectionTargets = ReturnType<typeof selectionTargets>;
