import { actionablePaths, commandPath, selectedItems, type SelectionState } from "./selection";
import { inspectorTarget, type FolderIndex } from "./session";

// Derive all panes and commands from the same folder snapshot. The displayed
// JPEG, the selected card and the file under a tree command can all differ.
export function selectionTargets(
  selection: SelectionState,
  index: FolderIndex,
  focus: string | null,
  currentFolder: string,
) {
  const selected = selectedItems(selection);
  const primary = selected.length === 1 ? selected[0] : null;
  const card = primary?.isJpeg ? index.cards.get(primary.path) : undefined;
  const focusedCard = focus ? index.cards.get(focus) : undefined;
  const inspector = primary && !primary.isDir ? inspectorTarget(primary, focus, index) : null;
  const treePaths = new Set(selected.map(item =>
    item.rowPath ?? (focus && focusedCard?.path === item.path ? focus : item.path),
  ));
  const commandPaths = selected.map(commandPath);

  return {
    selected, primary, card, inspector, treePaths,
    commandPaths,
    filePaths: actionablePaths(commandPaths, currentFolder),
    preview: card?.source ?? null,
    cardPaths: new Set(selected.map(item => item.path)),
    // The backend expands position edits to the shot's writable companions.
    positionPaths: selected.filter(item => item.isJpeg).map(item => item.path),
  };
}

export type SelectionTargets = ReturnType<typeof selectionTargets>;
