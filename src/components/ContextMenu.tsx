type ContextMenuProps = {
  x: number;
  y: number;
  onCopy: () => void;
  onCut: () => void;
  onPaste: () => void;
  onRename: () => void;
  onNewFolder: () => void;
  onTrash: () => void;
  onSetPosition?: () => void;
  canSetPosition?: boolean;
};

export function ContextMenu({
  x,
  y,
  onCopy,
  onCut,
  onPaste,
  onRename,
  onNewFolder,
  onTrash,
  onSetPosition,
  canSetPosition = false,
}: ContextMenuProps) {
  return (
    <div className="context-menu" style={{ left: x, top: y }}>
      <button type="button" onClick={onCopy}>
        Copy
      </button>
      <button type="button" onClick={onCut}>
        Cut
      </button>
      <button type="button" onClick={onPaste}>
        Paste
      </button>
      <button type="button" onClick={onRename}>
        Rename
      </button>
      <button type="button" onClick={onNewFolder}>
        New folder
      </button>
      <button type="button" onClick={onTrash}>
        Move to Trash
      </button>
      <button type="button" onClick={onSetPosition} disabled={!canSetPosition}>
        Set position
      </button>
    </div>
  );
}
