import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { availableAiApps, type AiApp } from "../backend";
import type { RenameTarget } from "../types";
import { FileName } from "./FileName";

type ContextMenuProps = {
  x: number;
  y: number;
  onEmpty: () => void;
  renameKind?: RenameTarget["kind"];
  fileName?: string;
  onOpen: () => void;
  onOpenWith: () => void;
  onEdit?: () => void;
  onRenderJpg?: () => void;
  onOpenInFileManager?: () => void;
  onOpenAiChat?: (app: AiApp) => void;
  onCopy?: () => void;
  onCut?: () => void;
  onPaste?: () => void;
  onRename?: () => void;
  onNewFolder?: () => void;
  onDelete?: () => void;
  onSetPosition?: () => void;
};

export function fileManagerLabel(platform: string) {
  if (platform.startsWith("Win")) return "Open in Explorer";
  if (platform.startsWith("Mac")) return "Open in Finder";
  return "Open in File Manager";
}

export function ContextMenu({
  x,
  y,
  onEmpty,
  renameKind,
  fileName,
  onOpen,
  onOpenWith,
  onEdit,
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
}: ContextMenuProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [apps, setApps] = useState<Record<AiApp, boolean>>();
  const canChat = !!onOpenAiChat;
  useEffect(() => {
    if (!canChat) return;
    let active = true;
    void availableAiApps().then(result => {
      if (active) setApps(result);
    }).catch(() => { /* Keep unavailable integrations hidden. */ });
    return () => { active = false; };
  }, [canChat]);

  useLayoutEffect(() => {
    const menu = ref.current!;
    if (!menu.querySelector("button")) return onEmpty();
    menu.style.left = Math.max(0, Math.min(x, window.innerWidth - menu.offsetWidth)) + "px";
    menu.style.top = Math.max(0, Math.min(y, window.innerHeight - menu.offsetHeight)) + "px";
  });

  useLayoutEffect(() => {
    const menu = ref.current!;
    const previous = document.activeElement;
    menu.querySelector<HTMLButtonElement>("button")?.focus({ preventScroll: true });
    return () => {
      if (previous instanceof HTMLElement && previous.isConnected && menu.contains(document.activeElement)) {
        previous.focus({ preventScroll: true });
      }
    };
  }, []);

  function navigate(event: React.KeyboardEvent<HTMLDivElement>) {
    const { key } = event;
    if (!["ArrowDown", "ArrowUp", "Home", "End", "Tab"].includes(key)) return;
    event.preventDefault();
    const items = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>("button"));
    const current = items.findIndex(item => item === document.activeElement);
    const backwards = key === "ArrowUp" || (key === "Tab" && event.shiftKey);
    const next = key === "Home" ? 0 : key === "End" ? items.length - 1
      : (current + (backwards ? -1 : 1) + items.length) % items.length;
    items[next]?.focus({ preventScroll: true });
  }

  return (
    <div className="context-menu" ref={ref} onKeyDown={navigate}>
      {fileName && (
        <>
          <button type="button" className="open-file" onClick={onOpen} aria-label="Open">
            Open
            <FileName name={fileName} className="open-file-name" />
          </button>
          {onEdit && <button type="button" onClick={onEdit}>Edit</button>}
          <button type="button" className="open-with" onClick={onOpenWith}>Open with…</button>
          {onRenderJpg && <button type="button" onClick={onRenderJpg}>Render JPG</button>}
        </>
      )}
      {onOpenInFileManager && (
        <button type="button" className="open-with" onClick={onOpenInFileManager}>
          {fileManagerLabel(navigator.platform)}
        </button>
      )}
      {onCopy && <button type="button" onClick={onCopy}>Copy</button>}
      {onCut && <button type="button" onClick={onCut}>Cut</button>}
      {onRename && (
        <button type="button" onClick={onRename}>
          {renameKind === "folder" ? "Rename folder…" : renameKind === "shot" ? "Rename photoshot…" : "Rename file…"}
        </button>
      )}
      {onDelete && <button type="button" onClick={onDelete}>Delete…</button>}
      {onSetPosition && <button type="button" onClick={onSetPosition}>Set position</button>}
      {onNewFolder && <button type="button" onClick={onNewFolder}>New folder</button>}
      {onPaste && <button type="button" onClick={onPaste}>Paste</button>}
      {onOpenAiChat && apps && (apps.vscode || apps.codex) && (
        <div role="group" aria-label="Open with AI" className="open-ai">
          {apps.vscode && <button type="button" onClick={() => onOpenAiChat("vscode")}>Open in VS Code Chat</button>}
          {apps.codex && <button type="button" onClick={() => onOpenAiChat("codex")}>Open in Codex</button>}
        </div>
      )}
    </div>
  );
}
