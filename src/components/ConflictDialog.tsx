import { useLayoutEffect, useRef } from "react";
import type { ConflictChoice } from "../types";
import { formatPath } from "../format";

type ConflictDialogProps = {
  name: string;
  targets: string[];
  replaceBlocked?: string;
  isDir?: boolean;
  applyToRest: boolean;
  onApplyToRestChange: (value: boolean) => void;
  onChoice: (choice: ConflictChoice) => void;
  onCancel: () => void;
};

export function ConflictDialog({
  name,
  targets,
  replaceBlocked,
  isDir = false,
  applyToRest,
  onApplyToRestChange,
  onChoice,
  onCancel,
}: ConflictDialogProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);

  useLayoutEffect(() => {
    const element = dialog.current!;
    element.showModal();
    cancel.current!.focus();
    // Close before React removes the dialog so the browser restores focus.
    return () => element.close();
  }, [targets]);

  return (
    <dialog
      ref={dialog}
      className="dialog conflict-dialog"
      aria-labelledby="conflict-title"
      aria-describedby="conflict-description"
      onCancel={onCancel}
    >
      <strong id="conflict-title">{isDir ? "Folder" : "File"} conflict for {name}</strong>
      <p id="conflict-description">{replaceBlocked ?? "Replace affects the following paths."}</p>
      <ul className="dialog-list">{targets.map(path => <li key={path}>{formatPath(path)}</li>)}</ul>
      <label>
        <input
          type="checkbox"
          checked={applyToRest}
          onChange={(event) => onApplyToRestChange(event.target.checked)}
        />
        Apply to remaining conflicts
      </label>
      <div className="dialog-actions">
        {(["replace", "skip", "keepBoth"] as ConflictChoice[]).map((choice) => (
          <button key={choice} type="button" disabled={choice === "replace" && !!replaceBlocked}
            onClick={() => onChoice(choice)}>
            {choice === "keepBoth" ? "Keep both" : choice === "replace" ? "Replace" : "Skip"}
          </button>
        ))}
        <button ref={cancel} type="button" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </dialog>
  );
}
