type TrashDialogProps = {
  targets: string[];
  onConfirm: () => void;
  onCancel: () => void;
};

export function TrashDialog({ targets, onConfirm, onCancel }: TrashDialogProps) {
  return (
    <div className="dialog-backdrop">
      <div className="dialog">
        <p>Move {targets.length} item(s) to Trash?</p>
        <ul className="dialog-list">
          {targets.map((path) => (
            <li key={path}>{path}</li>
          ))}
        </ul>
        <div className="dialog-actions">
          <button type="button" autoFocus onClick={onConfirm}>
            Move to Trash
          </button>
          <button type="button" onClick={onCancel}>
            Cancel
          </button>
        </div>
      </div>
    </div>
  );
}
