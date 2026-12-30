import { useLayoutEffect, useRef } from "react";
import type { AiApp } from "../backend";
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
  fileName?: string;
  onOpen: () => void;
  onOpenWith: () => void;
  onRenderJpg?: () => void;
  onOpenInFileManager?: () => void;
  onOpenAiChat?: (app: AiApp) => void;
  onCopy: () => void;
  onCut: () => void;
  onPaste: () => void;
  onRename: () => void;
  onNewFolder: () => void;
  onDelete: () => void;
  onSetPosition?: () => void;
  canSetPosition?: boolean;
};

export function fileManagerLabel(platform: string) {
  if (platform.startsWith("Win")) return "Open in Explorer";
  if (platform.startsWith("Mac")) return "Open in Finder";
  return "Open in File Manager";
}

export function ContextMenu({
  x,
  y,
  readOnly,
  canTransfer,
  canCut,
  canDelete,
  canRename,
  renameKind,
  fileName,
  onOpen,
  onOpenWith,
  onRenderJpg,
  onOpenInFileManager,
  onOpenAiChat,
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
  }, [x, y, fileName, renameKind, !!onOpenInFileManager, !!onOpenAiChat]);

  return (
    <div className="context-menu" ref={ref}>
      {fileName && (
        <>
          <button type="button" className="open-file" onClick={onOpen} aria-label="Open">
            Open
            <FileName name={fileName} className="open-file-name" />
          </button>
          <button type="button" className="open-with" onClick={onOpenWith}>Open with…</button>
          {onRenderJpg && <button type="button" disabled={readOnly} onClick={onRenderJpg}>Render JPG</button>}
        </>
      )}
      {onOpenInFileManager && (
        <button type="button" className="open-with" onClick={onOpenInFileManager}>
          {fileManagerLabel(navigator.platform)}
        </button>
      )}
      {onOpenAiChat && (
        <div role="group" aria-label="Open with AI" className="open-ai">
          <button type="button" onClick={() => onOpenAiChat("vscode")}>Open in VS Code Chat</button>
          <button type="button" onClick={() => onOpenAiChat("codex")}>Open in Codex</button>
        </div>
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
