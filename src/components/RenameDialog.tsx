import { useEffect, useRef, useState } from "react";
import { errorMessage } from "../backend";
import type { RenameTarget } from "../types";

type RenameDialogProps = {
  target: RenameTarget;
  onCommit: (name: string) => Promise<void>;
  onCancel: () => void;
};

export function RenameDialog({ target, onCommit, onCancel }: RenameDialogProps) {
  const [value, setValue] = useState(target.name);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const element = dialog.current!;
    element.showModal();
    const input = element.querySelector("input")!;
    const dot = target.name.lastIndexOf(".");
    input.setSelectionRange(0, target.kind === "file" && dot > 0 ? dot : target.name.length);
    return () => element.close();
  }, [target]);

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    if (busy || !value.trim()) return;
    if (value.trim() === target.name) return onCancel();
    setBusy(true);
    try {
      await onCommit(value.trim());
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  return (
    <dialog
      ref={dialog}
      className="dialog rename-dialog"
      aria-labelledby="rename-title"
      onCancel={(event) => {
        event.preventDefault();
        if (!busy) onCancel();
      }}
    >
      <form onSubmit={submit}>
        <label id="rename-title" htmlFor="rename-input">
          Rename {target.kind === "shot" ? "photoshot" : target.kind}
        </label>
        <input
          id="rename-input"
          autoFocus
          disabled={busy}
          value={value}
          onChange={(event) => setValue(event.target.value)}
        />
        {target.kind === "shot" && <p>All files in this photoshot will keep their original extensions.</p>}
        {error && <p className="app-error" role="alert">{error}</p>}
        <div className="dialog-actions">
          <button type="button" disabled={busy} onClick={onCancel}>Cancel</button>
          <button type="submit" disabled={busy || !value.trim()}>Rename</button>
        </div>
      </form>
    </dialog>
  );
}
