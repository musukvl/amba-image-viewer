import type { SelectionItem } from "../types";

type TrashDialogProps = {
  targets: SelectionItem[];
  onConfirm: () => void;
  onCancel: () => void;
};

export function TrashDialog({ targets, onConfirm, onCancel }: TrashDialogProps) {
  return (
    <div className="dialog-backdrop">
      <div className="dialog">
        <p>Move {targets.length} item(s) to Trash?</p>
        <ul className="dialog-list">
          {targets.map((item) => (
            <li key={item.path}>{item.name}</li>
          ))}
        </ul>
        <div className="dialog-actions">
          <button type="button" onClick={onConfirm}>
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
