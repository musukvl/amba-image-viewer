import type { ConflictChoice } from "../types";

type ConflictDialogProps = {
  name: string;
  applyToRest: boolean;
  onApplyToRestChange: (value: boolean) => void;
  onChoice: (choice: ConflictChoice) => void;
};

export function ConflictDialog({
  name,
  applyToRest,
  onApplyToRestChange,
  onChoice,
}: ConflictDialogProps) {
  return (
    <div className="dialog-backdrop">
      <div className="dialog">
        <p>A file named {name} already exists.</p>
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
        </div>
      </div>
    </div>
  );
}
