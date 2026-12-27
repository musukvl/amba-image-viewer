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
  return (
    <div className="dialog-backdrop">
      <div className="dialog conflict-dialog">
        <p>
          {isDir ? "Folder" : "File"} conflict for {name}.{" "}
          {replaceBlocked ?? "Replace affects the following paths."}
        </p>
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
          <button type="button" onClick={onCancel}>
            Cancel
          </button>
        </div>
      </div>
    </div>
  );
}
