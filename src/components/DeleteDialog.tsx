import { useEffect, useRef } from "react";
import type { DeleteTarget } from "../backend";
import { formatPath } from "../format";

type DeleteDialogProps = {
  targets: DeleteTarget[];
  onConfirm: () => void;
  onCancel: () => void;
};

export function DeleteDialog({ targets, onConfirm, onCancel }: DeleteDialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);

  return (
    <dialog
      ref={ref}
      className="dialog delete-dialog"
      aria-labelledby="delete-title"
      onCancel={onCancel}
    >
      <strong id="delete-title">
        Permanently delete {targets.length} {targets.length === 1 ? "item" : "items"}?
      </strong>
      <p>This cannot be undone. {targets.some((item) => item.isDir) &&
        "Deleting a folder also deletes everything inside it."}</p>
      <ul className="dialog-list">
        {targets.map(({ path, isDir }) => (
          <li key={path}>{formatPath(path)}{isDir && <strong> (folder)</strong>}</li>
        ))}
      </ul>
      <div className="dialog-actions">
        <button type="button" autoFocus onClick={onCancel}>Cancel</button>
        <button type="button" className="delete-confirm" onClick={onConfirm}>
          Delete permanently
        </button>
      </div>
    </dialog>
  );
}
