type RenameDialogProps = {
  value: string;
  onChange: (value: string) => void;
  onCommit: () => void;
  onCancel: () => void;
};

export function RenameDialog({ value, onChange, onCommit, onCancel }: RenameDialogProps) {
  return (
    <div className="dialog-backdrop">
      <div className="dialog">
        <p>Rename</p>
        <input
          autoFocus
          value={value}
          onChange={(event) => onChange(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              onCommit();
            }
            if (event.key === "Escape") {
              onCancel();
            }
          }}
        />
        <div className="dialog-actions">
          <button type="button" onClick={onCommit}>
            Rename
          </button>
          <button type="button" onClick={onCancel}>
            Cancel
          </button>
        </div>
      </div>
    </div>
  );
}
