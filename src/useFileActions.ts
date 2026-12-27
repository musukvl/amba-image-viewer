import { actionsFor, oneDriveRoot } from "./storage";
import { useState, useRef, useEffect } from "react";
import { type DeleteTarget, executeTransfer, createFolder, errorMessage, listDir, planTransfer,
  readClipboardFiles, renamePath, previewDelete, deletePaths, watchFolder, writeClipboardFiles } from "./backend";
import { commandTarget, navigationAfterRename, renameSelection, toSelection } from "./session";
import { actionableSelection as actionableSelectionItems, deleteSelectionPaths, selectionFromItems, selectedItems, type SelectionState } from "./selection";
import type { ConflictChoice, RenameTarget } from "./types";
import { formatPath, isFolderAncestor, parentPath, rebasePath } from "./format";
import { fileName, nextUntitledName, transferSummary } from "./transfer";
import { remainingCutPaths, transfer, type Decision } from "./transferController";
import type { useFolderSession } from "./useFolderSession";
type ClipboardState = {
  mode: "copy" | "cut";
  paths: string[];
} | null;


export function useFileActions(
  { session, navigateTo, refreshFolder, captureDestination }: Pick<ReturnType<typeof useFolderSession>, "session" | "navigateTo" | "refreshFolder" | "captureDestination">,
  rootPaths: Set<string>, notify: (message:string,error?:boolean)=>void,
  setSelection: (selection: SelectionState)=>void,
  selectionBlocked: boolean,
) {
  const { index, folder: { path: currentFolder, entries }, selection } = session;
  const selected = selectedItems(selection);
  const primary = selected.length === 1 ? selected[0] : null;
  const clipboard = useRef<ClipboardState>(null);
  const clipboardWrite = useRef(Promise.resolve());
  const [renameTarget, setRenameTarget] = useState<RenameTarget | null>(null);
  const [folderMove, setFolderMove] = useState<[string, string] | null>(null);
  const [deleteTargets, setDeleteTargets] = useState<{
    paths: string[];
    confirmed: DeleteTarget[];
  } | null>(null);
  const transferRef = useRef(false);
  const [conflict, setConflict] = useState<{
    name: string;
    targets: string[];
    replaceBlocked?: string;
    resolve: (value: Decision | null) => void;
  } | null>(null);
  const [applyToRest, setApplyToRest] = useState(false);

  async function startTransfer(sources: string[], destDir: string, mode: "copy" | "cut", isCurrent?: () => boolean) {
    if (!actions(destDir).create || sources.some(p => !actions(p).transfer || (mode === "cut" && !actions(p).remove))) {
      return notify("Transfer unavailable for this location", true);
    }
    if (!sources.length || transferRef.current) return;
    transferRef.current = true;
    try {
      const { outcomes, cancelled, plan } = await transfer({ sources, destDir, mode }, {
        isCurrent,
        plan: planTransfer,
        execute: executeTransfer,
        reviewAgain: () => window.confirm(
          "Files changed during review. No files were transferred. Start a new review and discard previous choices?",
        ),
        decide: item => new Promise(resolve => {
          setApplyToRest(false);
          const targets = [...new Set([...item.destinations, ...item.obsolete]
            .filter(file => file.revision !== "NotFound").map(file => file.path))];
          setConflict({name: fileName(item.source), targets, replaceBlocked: item.replaceBlocked, resolve});
        }),
      });
      const done = outcomes.filter(o => o.status === "completed" && o.step !== "trash").length;
      const skipped = outcomes.filter(o => o.status === "skipped").length;
      const errors = outcomes.filter(o => o.status === "failed").map(o =>
        [formatPath(o.path), o.step, o.error, ...o.recoveryPaths.map(formatPath)].join(" · "));
      const copied = mode === "cut" ? outcomes.filter(o => o.status === "completed" && o.step === "copy").length : 0;
      const summary = transferSummary(mode, done - copied, skipped) +
        (copied ? " · " + transferSummary("copy", copied, 0) : "");
      if (plan && mode === "cut" && clipboard.current?.paths === sources) {
        const paths = remainingCutPaths(outcomes, plan);
        clipboard.current = paths.length ? { mode: "cut", paths } : null;
        if (errors.length > paths.length) errors.push("Review failed files before selecting them again.");
      }
      notify([cancelled && "Transfer cancelled", summary, ...errors].filter(Boolean).join(" · "), !!errors.length);
    } catch (err) {
      notify(errorMessage(err),true);
    } finally {
      transferRef.current = false;
      await refreshFolder(currentFolder, true);
    }
  }

  const conflictDialog = conflict && {
    name: conflict.name,
    targets: conflict.targets,
    replaceBlocked: conflict.replaceBlocked,
    isDir: entries.some(entry => entry.name === conflict.name && entry.isDir),
    applyToRest,
    onApplyToRestChange: setApplyToRest,
    onChoice: (choice: ConflictChoice) => {
      conflict.resolve({choice, remaining: applyToRest});
      setConflict(null);
    },
    onCancel: () => { conflict.resolve(null); setConflict(null); },
  };

  const actions = (path: string) => actionsFor(path, session.folder.location, index, rootPaths);
  const items = actionableSelectionItems(selected.map(item => commandTarget(item, index)), currentFolder);
  const complete = !selectionBlocked && items.length > 0 && items.length === selected.length;
  const canTransfer = complete && items.every(item => actions(item.path).transfer);
  const canDelete = complete && items.every(item => actions(item.path).remove);
  const canCut = canTransfer && canDelete;
  const photos = selected.filter(item => item.isJpeg);
  const canSetPosition = !selectionBlocked && photos.length > 0 && photos.every(item => actions(item.path).position);

  function copySelection(mode: "copy" | "cut") {
    if (!canTransfer || (mode === "cut" && !canCut)) return;
    const paths = items.map((item) => item.path);
    if (!paths.length) return;
    const selection = { mode, paths };
    clipboard.current = selection;
    const count = paths.length === 1 ? "1 item" : `${paths.length} items`;
    notify(`${count} ready to ${mode === "copy" ? "copy" : "move"}`);
    // GNOME clipboard owners may stat every source through a busy FUSE mount.
    if (mode === "cut" || paths.some(oneDriveRoot)) return;

    // Serialize writes so a quick second copy or paste cannot race the first one.
    clipboardWrite.current = clipboardWrite.current.then(async () => {
      if (clipboard.current !== selection) return;
      try {
        await writeClipboardFiles(paths);
        if (clipboard.current === selection) clipboard.current = null;
      } catch {
        if (clipboard.current === selection) notify(`${count} ready to copy within Amba only`);
      }
    });
  }

  async function pasteInto(destDir: string) {
    if (!actions(destDir).create || transferRef.current) return;
    try {
      const isCurrent = captureDestination(destDir);
      if (!isCurrent()) return notify("Wait for the folder to open before pasting", true);
      await clipboardWrite.current;
      const local = clipboard.current;
      const paths = local?.paths ?? (await readClipboardFiles());
      if (!isCurrent()) return notify("Paste cancelled because the folder changed");
      if (!paths.length) {
        notify("No files on the clipboard");
        return;
      }
      await startTransfer(paths, destDir, local?.mode ?? "copy", isCurrent);
    } catch (err) {
      notify(errorMessage(err), true);
    }
  }

  const deleteRequest = useRef(0);
  const selectionKey = JSON.stringify(selected.map((item) => item.rowPath ?? item.path));
  useEffect(() => {
    deleteRequest.current++;
    setDeleteTargets(null);
  }, [currentFolder, selectionKey, selectionBlocked]);

  async function runDelete() {
    const id = ++deleteRequest.current;
    if (!canDelete) return;
    const paths = deleteSelectionPaths(items, currentFolder);
    if (!paths.length) return;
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
      notify(result.partialFailure ?? result.message, Boolean(result.partialFailure));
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

  async function beginNewFolder() {
    if (!actions(currentFolder).create) return;
    try {
      const listing = await listDir(currentFolder, true);
      const name = nextUntitledName(listing.map((entry) => entry.name));
      const result = await createFolder(currentFolder, name);
      notify(result.message);
      const opened = await refreshFolder(currentFolder, true);
      const created = opened?.entries.find((entry) => entry.name === name);
      if (created) {
        const item = toSelection(created);
        setSelection(selectionFromItems([item], true));
        beginRename({ kind: "folder", name, path: created.path });
      }
    } catch (err: unknown) {
      notify(errorMessage(err),true);
    }
  }


  return { canSetPosition, canDelete, canTransfer, canCut, copySelection, pasteInto, startTransfer, conflictDialog, folderMove, beginRename, defaultRename, canRename,
    renameTarget, setRenameTarget, commitRename, beginNewFolder, deleteRequest, deleteTargets, setDeleteTargets, runDelete, confirmDelete };
}
