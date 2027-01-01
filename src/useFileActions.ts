import type { OperationReport } from "./components/OperationResults";
import { actionsFor } from "./storage";
import { useState, useRef, useEffect } from "react";
import { type DeleteTarget, createFolder, errorMessage, listDir, renamePath,
  previewDelete, deletePaths, watchFolder } from "./backend";
import type { SelectionTargets } from "./selectionTargets";
import { clipboardSelection, navigationAfterRename, renameSelection, toSelection } from "./session";
import { selectionFromItems, type SelectionState } from "./selection";
import type { RenameTarget } from "./types";
import { isFolderAncestor, parentPath, rebasePath } from "./format";
import { fileName, nextUntitledName } from "./transfer";
import { useTransfers } from "./useTransfers";
import type { useFolderSession } from "./useFolderSession";

export function useFileActions(
  folders: Pick<ReturnType<typeof useFolderSession>, "session" | "navigateTo" | "refreshFolder" | "captureDestination">,
  targets: SelectionTargets,
  treeView: "shots" | "folders",
  rootPaths: Set<string>, notify: (message:string,error?:boolean)=>void,
  setSelection: (selection: SelectionState)=>void,
  selectionBlocked: boolean,
  showFailure: (report: OperationReport) => void,
) {
  const { session, navigateTo, refreshFolder } = folders;
  const { index, folder: { path: currentFolder } } = session;
  const { selected, primary, filePaths, positionPaths } = targets;
  const [renameTarget, setRenameTarget] = useState<RenameTarget | null>(null);
  const [folderMove, setFolderMove] = useState<[string, string] | null>(null);
  const [deleteTargets, setDeleteTargets] = useState<{
    paths: string[];
    confirmed: DeleteTarget[];
  } | null>(null);

  const actions = (path: string) => actionsFor(path, session.folder.location, index, rootPaths);
  const { stage, canPasteInto, pasteInto, startTransfer, conflictDialog } = useTransfers(folders, actions, notify, showFailure);
  const complete = !selectionBlocked && filePaths.length > 0 && filePaths.length === selected.length;
  const canTransfer = complete && filePaths.every(path => actions(path).transfer);
  const canDelete = complete && filePaths.every(path => actions(path).remove);
  const canCut = canTransfer && canDelete;
  const canSetPosition = !selectionBlocked && positionPaths.length > 0 && positionPaths.every(path => actions(path).position);

  function copySelection(mode: "copy" | "cut") {
    if (!canTransfer || (mode === "cut" && !canCut)) return;
    stage({ mode, ...clipboardSelection(selected, session.folder, treeView) });
  }

  const deleteRequest = useRef(0);
  const selectionKey = JSON.stringify(targets.commandPaths);
  useEffect(() => {
    deleteRequest.current++;
    setDeleteTargets(null);
  }, [currentFolder, selectionKey, selectionBlocked]);

  async function runDelete() {
    const id = ++deleteRequest.current;
    if (!canDelete) return;
    const paths = filePaths;
    try {
      const confirmed = await previewDelete(paths);
      if (id !== deleteRequest.current) return;
      if (confirmed.length && !confirmed.some((target) => target.path === currentFolder))
        setDeleteTargets({ paths, confirmed });
    } catch (err) {
      if (id === deleteRequest.current) notify(errorMessage(err), true);
    }
  }

  async function confirmDelete() {
    if (!deleteTargets || !canDelete) return;
    const { paths, confirmed } = deleteTargets;
    setDeleteTargets(null);
    try {
      const result = await deletePaths(paths, confirmed);
      if (result.outcomes.some(row => row.status === "failed")) {
        showFailure({
          title: "Deletion incomplete",
          outcomes: result.outcomes,
          instructions: "Review the files that remain before starting another deletion.",
        });
        notify("Deletion incomplete · View results", true);
      } else {
        notify(result.message);
      }
      await refreshFolder(currentFolder, false);
    } catch (err) {
      notify(errorMessage(err), true);
      await refreshFolder(currentFolder);
    }
  }

  function defaultRename(): RenameTarget | null {
    if (primary) return renameSelection(primary, index);
    if (selected.length || !currentFolder) return null;
    return { kind: "folder", path: currentFolder, name: fileName(currentFolder) };
  }

  function canRename(target: RenameTarget | null) {
    return !selectionBlocked && !!target && actions(target.path).rename;
  }

  function beginRename(target = defaultRename()) {
    if (canRename(target)) setRenameTarget(target);
  }

  async function commitRename(nextName: string) {
    if (!renameTarget) return;
    const { path, kind } = renameTarget;
    // A Windows watcher can hold the folder, or an ancestor, open during rename.
    const activeFolder = kind === "folder" && isFolderAncestor(path, currentFolder);
    let resumeWatch = activeFolder;
    try {
      if (activeFolder) await watchFolder("");
      const changes = await renamePath(renameTarget, nextName);
      setRenameTarget(null);
      const [from, to] = changes[0];
      const target = navigationAfterRename(session, renameTarget, changes);
      if (kind === "folder") {
        setFolderMove([from, to]);
        const folder = rebasePath(currentFolder, from, to);
        if (folder !== currentFolder) {
          const opened = await navigateTo(folder, target);
          resumeWatch = !opened;
          return;
        }
      }
      if (parentPath(to) === currentFolder) {
        await navigateTo(currentFolder, target);
      } else {
        await refreshFolder(currentFolder);
      }
    } finally {
      if (resumeWatch) await watchFolder(currentFolder);
    }
  }

  async function beginNewFolder(parent: string) {
    if (!actions(parent).create) return;
    const stillHere = folders.captureDestination(currentFolder);
    try {
      const listing = await listDir(parent, true);
      const name = nextUntitledName(listing.map((entry) => entry.name));
      const result = await createFolder(parent, name);
      if (!stillHere()) return;
      notify(result.message);
      const opened = await refreshFolder(currentFolder, true);
      if (!stillHere()) return;
      const created = parent === currentFolder && opened?.entries.find(entry => entry.name === name);
      if (created) setSelection(selectionFromItems([toSelection(created)], true));
      const path = created ? created.path : result.outcomes[0]?.path;
      if (path) beginRename({ kind: "folder", name, path });
    } catch (err: unknown) {
      notify(errorMessage(err),true);
    }
  }


  return { canSetPosition, canDelete, canTransfer, canCut, copySelection, canPasteInto, pasteInto, startTransfer, conflictDialog, folderMove, beginRename, defaultRename, canRename,
    renameTarget, setRenameTarget, commitRename, beginNewFolder, deleteRequest, deleteTargets, setDeleteTargets, runDelete, confirmDelete };
}
