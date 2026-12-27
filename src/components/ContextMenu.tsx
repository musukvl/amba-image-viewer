import { useLayoutEffect, useRef } from "react";
import type { RenameTarget } from "../types";
import { FileName } from "./FileName";

type ContextMenuProps = {
  x: number;
  y: number;
  readOnly: boolean;
  canTransfer: boolean;
  canCut: boolean;
  canDelete: boolean;
  canRename: boolean;
  renameKind?: RenameTarget["kind"];
  openWithName?: string;
  onOpenWith: () => void;
  onCopy: () => void;
  onCut: () => void;
  onPaste: () => void;
  onRename: () => void;
  onNewFolder: () => void;
  onDelete: () => void;
  onSetPosition?: () => void;
  canSetPosition?: boolean;
};

export function ContextMenu({
  x,
  y,
  readOnly,
  canTransfer,
  canCut,
  canDelete,
  canRename,
  renameKind,
  openWithName,
  onOpenWith,
  onCopy,
  onCut,
  onPaste,
  onRename,
  onNewFolder,
  onDelete,
  onSetPosition,
  canSetPosition = false,
}: ContextMenuProps) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const menu = ref.current!;
    menu.style.left = Math.max(0, Math.min(x, window.innerWidth - menu.offsetWidth)) + "px";
    menu.style.top = Math.max(0, Math.min(y, window.innerHeight - menu.offsetHeight)) + "px";
  }, [x, y, openWithName, renameKind]);

  return (
    <div className="context-menu" ref={ref}>
      {openWithName && (
        <button type="button" className="open-with" onClick={onOpenWith} aria-label="Open with…">
          Open with…
          <FileName name={openWithName} className="open-with-name" />
        </button>
      )}
      <button type="button" disabled={!canTransfer} onClick={onCopy}>
        Copy
      </button>
      <button type="button" disabled={!canCut} onClick={onCut}>
        Cut
      </button>
      <button type="button" disabled={readOnly} onClick={onPaste}>
        Paste
      </button>
      <button type="button" disabled={!canRename} onClick={onRename}>
        {renameKind === "folder" ? "Rename folder…" : renameKind === "shot" ? "Rename photoshot…" : "Rename file…"}
      </button>
      <button type="button" disabled={readOnly} onClick={onNewFolder}>
        New folder
      </button>
      <button type="button" disabled={!canDelete} onClick={onDelete}>
        Delete…
      </button>
      <button type="button" onClick={onSetPosition} disabled={!canSetPosition}>
        Set position
      </button>
    </div>
  );
}
