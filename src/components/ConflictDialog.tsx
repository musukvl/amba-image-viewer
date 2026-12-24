import type { ConflictChoice } from "../types";

type ConflictDialogProps = {
  name: string;
  isDir?: boolean;
  applyToRest: boolean;
  onApplyToRestChange: (value: boolean) => void;
  onChoice: (choice: ConflictChoice) => void;
  onCancel: () => void;
};

export function ConflictDialog({
  name,
  isDir = false,
  applyToRest,
  onApplyToRestChange,
  onChoice,
  onCancel,
}: ConflictDialogProps) {
  return (
    <div className="dialog-backdrop">
      <div className="dialog">
        <p>
          {isDir ? "A folder" : "A file"} named {name} already exists.
        </p>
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
            <button key={choice} type="button" onClick={() => onChoice(choice)}>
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
