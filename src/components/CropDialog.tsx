import { useLayoutEffect, useRef, useState } from "react";
import { asRecipe, original, preset, quarterTurn, ratios, straighten, type Recipe, type Edit } from "../crop";
import { PhotoSurface, type Photo } from "./PhotoSurface";

type Props = {
  path: string;
  outputName: string;
  photo: Photo;
  source: string;
  initial: Edit;
  saving: boolean;
  error: string;
  onSave: (recipe: Recipe) => void;
  onClose: () => void;
};

export function CropDialog({ path, outputName, photo, source, initial, saving, error, onSave, onClose }: Props) {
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
    <dialog ref={dialog} className="crop-dialog" aria-label="Crop & Rotate"
      onContextMenu={event => { event.preventDefault(); event.stopPropagation(); }}
      onCancel={event => { event.preventDefault(); if (!saving) onClose(); }}
    >
      <div className="crop-header">
        <strong>Crop &amp; Rotate</strong>
        <span>{path.split(/[\\/]/).pop()} → {outputName}</span>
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
      {error && <div role="alert" className="crop-error">{error}</div>}
      <fieldset className="viewer-toolbar crop-actions" disabled={saving}>
        <button type="button" onClick={() => change(original(size))}>Reset</button>
        <button type="button" onClick={() => onClose()}>Cancel</button>
        <button type="button" className="crop-save" disabled={!recipe}
          title={`Save the recipe and render ${outputName}`}
          onClick={() => recipe && onSave(recipe)}>{saving ? "Saving…" : "Save"}</button>
      </fieldset>
    </dialog>
  );
}
