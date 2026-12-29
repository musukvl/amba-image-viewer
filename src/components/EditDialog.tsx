import { useLayoutEffect, useRef, useState } from "react";
import { asRecipe, original, preset, quarterTurn, ratios, straighten, type Recipe, type CropState, type Edit } from "../crop";
import { PhotoSurface, type Photo } from "./PhotoSurface";

type Props = {
  settings: CropState;
  photo: Photo;
  initial: Edit;
  saving: boolean;
  error: string;
  onProfileChange: () => void;
  onSave: (recipe: Recipe, profile: string) => void;
  onClose: () => void;
};

export function EditDialog({ settings, photo, initial, saving, error, onProfileChange, onSave, onClose }: Props) {
  const { sourceName, source, outputName } = settings;
  const [profile, setProfile] = useState(settings.profile);
  const valid = profile.split(".").every(part =>
    /^[\p{L}\p{N}_-]+$/u.test(part) && part.toLowerCase() !== "arw");
  const stem = sourceName.slice(0, -source.length - 1);
  const extension = outputName.slice(outputName.lastIndexOf("."));
  const destination = profile === settings.profile ? outputName : `${stem}.${profile}${extension}`;
  const settingsName = `${stem}.${profile}.amba`;
  const dialog = useRef<HTMLDialogElement>(null);
  const [base, setBase] = useState(initial);
  const [edit, setEdit] = useState(initial);
  const recipe = asRecipe(source, photo.size, edit);
  const turns = Math.round(base.degrees / 90);
  const angle = ((edit.degrees - turns * 90 + 540) % 360) - 180;
  const { size } = photo;

  useLayoutEffect(() => {
    const node = dialog.current!;
    node.showModal();
    node.focus();
    return () => node.close();
  }, []);

  function change(next: Edit) {
    // Slider movements always start from the same frame so scrubbing back
    // restores its size. A new drag, preset or quarter turn changes the frame.
    setBase(next);
    setEdit(next);
  }

  return (
    <dialog ref={dialog} className="crop-dialog" aria-label="Edit"
      onContextMenu={event => { event.preventDefault(); event.stopPropagation(); }}
      onCancel={event => { event.preventDefault(); if (!saving) onClose(); }}
    >
      <div className="crop-header">
        <strong>Edit</strong>
        <div className="edit-file">Input <span title={sourceName}>{sourceName}</span></div>
        <label>Profile
          <input type="text" value={profile} disabled={saving} aria-invalid={!valid}
            spellCheck={false} autoComplete="off" onFocus={event => event.target.select()}
            onChange={event => { setProfile(event.target.value); onProfileChange(); }} />
        </label>
        <div className="edit-file">Output <span title={valid ? destination : undefined}>{valid ? destination : "—"}</span></div>
        <output>{Math.round(edit.crop.width)} × {Math.round(edit.crop.height)} px</output>
      </div>
      <fieldset className="viewer-toolbar crop-tools" disabled={saving}>
        {[false, true].map(clockwise => (
          <button type="button" key={String(clockwise)} onClick={() => change(quarterTurn(size, edit, clockwise))}
            aria-label={clockwise ? "Rotate right 90°" : "Rotate left 90°"}>
            <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true"
              fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
              <path transform={clockwise ? "translate(16 0) scale(-1 1)" : undefined}
                d="M2 2v4h4 M2 6a6 6 0 1 1 0 5" />
            </svg>
            90°
          </button>
        ))}
        <label>Aspect
          <select value={edit.crop.aspectRatio} onChange={event => change(preset(size, edit, event.target.value))}>
            {ratios.map(r => <option key={r} value={r}>{r[0].toUpperCase() + r.slice(1)}</option>)}
          </select>
        </label>
        <label>Straighten
          <input type="range" min={-45} max={45} step={0.1} value={angle}
            onChange={event => {
              const degrees = (turns * 900 + Math.round(event.target.valueAsNumber * 10) + 3600) % 3600;
              setEdit(straighten(size, base, degrees / 10));
            }} />
          <output>{angle.toFixed(1)}°</output>
        </label>
      </fieldset>
      <PhotoSurface photo={photo} edit={edit} onEdit={change} />
      {!valid ? <div role="alert" className="crop-error">
        Enter a profile like square or detail.print. Use letters, numbers, underscores or hyphens between dots. ARW is reserved.
      </div> : error && <div role="alert" className="crop-error">{error}</div>}
      <fieldset className="viewer-toolbar crop-actions" disabled={saving}>
        <button type="button" onClick={() => change(original(size))}>Reset</button>
        {valid && <span className="edit-settings" title={settingsName}>Settings · {settingsName}</span>}
        <button type="button" onClick={onClose}>Cancel</button>
        <button type="button" className="crop-save" disabled={!recipe || !valid}
          title={valid ? `Save ${settingsName} and render ${destination}` : undefined}
          onClick={() => recipe && onSave(recipe, profile)}>{saving ? "Saving…" : "Save"}</button>
      </fieldset>
    </dialog>
  );
}
