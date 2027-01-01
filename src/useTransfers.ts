import type { OperationReport } from "./components/OperationResults";
import { useRef, useState } from "react";
import { errorMessage, executeTransfer, planTransfer, readClipboardFiles, systemCut, writeClipboardFiles } from "./backend";
import { createFileClipboard } from "./fileClipboard";
import { isFolderAncestor } from "./format";
import { fileName, transferNotice } from "./transfer";
import { transfer, type Decision, type TransferSelection } from "./transferController";
import type { Capabilities, ConflictChoice } from "./types";
import type { useFolderSession } from "./useFolderSession";

export function useTransfers(
  { session, refreshFolder, captureDestination }: Pick<ReturnType<typeof useFolderSession>, "session" | "refreshFolder" | "captureDestination">,
  actions: (path: string) => Capabilities,
  notify: (message: string, error?: boolean) => void,
  showFailure: (report: OperationReport) => void,
) {
  const { path: currentFolder, entries } = session.folder;
  const [clipboard] = useState(() => createFileClipboard({
    read: readClipboardFiles, write: writeClipboardFiles,
    cut: /^(Win|Linux)/.test(navigator.platform) ? systemCut : undefined,
  }));
  const transferRef = useRef(false);
  const [conflict, setConflict] = useState<{
    name: string;
    targets: string[];
    replaceBlocked?: string;
    resolve: (value: Decision | null) => void;
  } | null>(null);
  const [applyToRest, setApplyToRest] = useState(false);

  function canTransfer({ sources, mode }: TransferSelection, destDir: string) {
    return actions(destDir).create && sources.every(p => actions(p).transfer && (mode !== "cut" || actions(p).remove));
  }

  async function startTransfer(selection: TransferSelection, destDir: string, isCurrent?: () => boolean) {
    const { sources, mode } = selection;
    if (!canTransfer(selection, destDir)) {
      return notify("Transfer unavailable for this location", true);
    }
    if (!sources.length || transferRef.current) return;
    transferRef.current = true;
    try {
      const result = await transfer({ sources, destDir, mode }, {
        isCurrent,
        plan: (paths, dest) => planTransfer(paths, dest, selection.children),
        execute: async (action, paths, dest, plan, choices) => {
          if (selection.children && action === "cut" && !(await clipboard.isCurrentCut(selection))) {
            throw new Error("Clipboard changed. No files were moved.");
          }
          return executeTransfer(action, paths, dest, plan, choices, selection.children);
        },
        reviewAgain: () => window.confirm(
          "Files changed during review. No files were transferred. Start a new review and discard previous choices?",
        ),
        decide: item => new Promise(resolve => {
          setApplyToRest(false);
          const targets = [...new Set([...item.destinations, ...item.obsolete]
            .filter(file => file.revision !== "NotFound").map(file => file.path))];
          setConflict({ name: fileName(item.source), targets, replaceBlocked: item.replaceBlocked, resolve });
        }),
      });

      const updatedCut = await clipboard.completeCut(selection, result.retryPaths);
      const notice = transferNotice(mode, result);
      if (notice.error) {
        const retry = updatedCut && result.retryPaths?.length
          ? "Paste again to review only the failed source items. Check any remaining companions separately."
          : "Check the source and destination before selecting failed files again.";
        showFailure({
          title: mode === "cut" ? "Move incomplete" : "Copy incomplete",
          instructions: retry + " If a recovery path is listed, preserve that file until you verify the result.",
          outcomes: result.outcomes,
        });
      }
      notify(notice.message, notice.error);
    } catch (err) {
      notify(errorMessage(err), true);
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
      conflict.resolve({ choice, remaining: applyToRest });
      setConflict(null);
    },
    onCancel: () => { conflict.resolve(null); setConflict(null); },
  };

  function stage(selection: TransferSelection) {
    const count = selection.sources.length === 1 ? "1 item" : selection.sources.length + " items";
    clipboard.stage(selection, scope => {
      const verb = selection.mode === "cut" ? "move" : "copy";
      notify(count + " ready to " + verb + (scope === "local" ? " within Amba only" : ""));
    });
  }

  async function canPasteInto(destDir: string) {
    if (!actions(destDir).create || transferRef.current) return false;
    const selection = await clipboard.read();
    return selection.sources.length > 0 && canTransfer(selection, destDir)
      && !selection.sources.some(path => isFolderAncestor(path, destDir));
  }

  async function pasteInto(destDir: string) {
    if (!actions(destDir).create || transferRef.current) return;
    try {
      // Tree menus may target a child of the displayed folder.
      const isCurrent = captureDestination(currentFolder);
      if (!isCurrent()) return notify("Wait for the folder to open before pasting", true);
      const selection = await clipboard.read();
      if (!isCurrent()) return notify("Paste cancelled because the folder changed");
      if (!selection.sources.length) return notify("No files on the clipboard");
      await startTransfer(selection, destDir, isCurrent);
    } catch (err) {
      notify(errorMessage(err), true);
    }
  }

  return { stage, canPasteInto, pasteInto, startTransfer, conflictDialog };
}
