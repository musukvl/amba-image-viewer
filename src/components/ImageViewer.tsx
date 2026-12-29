import { useEffect, useRef, useState, type ReactNode } from "react";
import "pixi.js/unsafe-eval";
import { Application, Graphics, Sprite, Texture } from "pixi.js";
import { errorMessage, readCrop } from "../backend";
import { original, type CropState } from "../crop";
import { CropDialog } from "./CropDialog";
import { PhotoSurface, type Photo, type ViewControls } from "./PhotoSurface";

type ImageViewerProps = {
  src: string | null;
  path?: string;
  revision: number;
  error: string | null;
  canGoPrevious?: boolean;
  canGoNext?: boolean;
  onPrevious?: () => void;
  onNext?: () => void;
};

export function ImageViewer({
  src, path, revision, error, canGoPrevious, canGoNext, onPrevious, onNext,
}: ImageViewerProps) {
  const [app, setApp] = useState<Application | null>(null);
  const [photo, setPhoto] = useState<(Photo & { src: string }) | null>(null);
  const [decodeError, setDecodeError] = useState<string | null>(null);
  const [initError, setInitError] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    let started = false;
    const instance = new Application();
    void instance.init({
      backgroundAlpha: 0,
      antialias: true,
      preference: "webgl",
      autoDensity: true,
      resolution: window.devicePixelRatio || 1,
    }).then(() => {
      started = true;
      if (disposed) instance.destroy(true);
      else setApp(instance);
    }).catch((err: unknown) => {
      if (!disposed) setInitError(errorMessage(err));
    });
    return () => {
      disposed = true;
      if (started) instance.destroy(true, { children: true, texture: true, textureSource: true });
    };
  }, []);

  useEffect(() => {
    setPhoto(null);
    setDecodeError(null);
    if (!app || !src) return;
    const image = new Image();
    let sprite: Sprite | undefined, mask: Graphics | undefined;
    image.crossOrigin = "anonymous";
    image.onload = () => {
      const width = image.naturalWidth, height = image.naturalHeight;
      const gl = "gl" in app.renderer ? app.renderer.gl : null;
      const max = gl?.getParameter(gl.MAX_TEXTURE_SIZE) ?? 4096;
      if (width > max || height > max) {
        setDecodeError(`This photo is too large to display (${width}×${height}).`);
        return;
      }
      try {
        sprite = new Sprite(Texture.from(image));
        sprite.anchor.set(0.5);
        mask = new Graphics();
        app.stage.addChild(sprite, mask);
        setPhoto({ src, app, sprite, mask, size: { width, height } });
      } catch (err) {
        setDecodeError(errorMessage(err));
      }
    };
    image.onerror = () => setDecodeError("Image cannot be decoded.");
    image.src = src;
    return () => {
      image.onload = image.onerror = null;
      if (!image.complete) image.removeAttribute("src");
      if (sprite && !sprite.destroyed) {
        sprite.mask = null;
        sprite.destroy({ texture: true, textureSource: true });
      }
      if (mask && !mask.destroyed) mask.destroy();
    };
  }, [app, src]);

  const shownError = error ?? initError ?? decodeError;
  const navigation = <>
    <button type="button" onClick={onPrevious} disabled={!canGoPrevious}>Previous</button>
    <button type="button" onClick={onNext} disabled={!canGoNext}>Next</button>
  </>;
  return (
    <div className="jpeg-viewer-shell">
      {!shownError && photo && photo.src === src
        ? <LoadedViewer key={src} photo={photo} path={path} revision={revision}>{navigation}</LoadedViewer>
        : <>
          <div className="viewer-toolbar">{navigation}</div>
          <div className="jpeg-viewer">
            {shownError ? <div className="viewer-error">{shownError}</div> :
              <div className="viewer-loading" role="status"><span className="viewer-spinner" />Loading…</div>}
          </div>
        </>}
    </div>
  );
}

function LoadedViewer({ photo, path, revision, children }: {
  photo: Photo; path?: string; revision: number; children: ReactNode;
}) {
  const [state, setState] = useState<CropState>();
  const [editing, setEditing] = useState(false);
  const [warning, setWarning] = useState("");
  const [compare, setCompare] = useState(false);
  const view = useRef<ViewControls>(null);
  const { size } = photo;
  const recipe = state?.recipe;
  const stale = recipe && (recipe.size[0] !== size.width || recipe.size[1] !== size.height);
  const edit = recipe && !stale
    ? { degrees: recipe.steps[0].degrees, crop: recipe.steps[1] }
    : original(size);

  useEffect(() => {
    if (!path || editing) return;
    let active = true;
    void readCrop(path).then(result => {
      if (!active) return;
      setState(result);
      setWarning("");
    }, err => {
      if (!active) return;
      setState(undefined);
      setWarning(errorMessage(err));
    });
    return () => { active = false; };
  }, [path, revision, editing]);

  useEffect(() => {
    if (editing) return;
    function key(event: KeyboardEvent) {
      if (event.defaultPrevented || (event.target as HTMLElement)?.closest("input,textarea,select,dialog")) return;
      if (event.key === "+" || event.key === "=") view.current?.zoomBy(1.15);
      else if (event.key === "-" || event.key === "_") view.current?.zoomBy(1 / 1.15);
      else if (event.key === "0") view.current?.fit();
      else return;
      event.preventDefault();
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [editing]);

  if (editing && state && path) {
    return <CropDialog path={path} photo={photo} state={state} initial={edit} onClose={saved => {
      if (saved) {
        setState(saved);
        setCompare(false);
      }
      setEditing(false);
    }} />;
  }

  return <>
    <div className="viewer-toolbar">
      {children}
      <button type="button" onClick={() => view.current?.zoomBy(1.15)}>Zoom in</button>
      <button type="button" onClick={() => view.current?.zoomBy(1 / 1.15)}>Zoom out</button>
      <button type="button" onClick={() => view.current?.fit()}>Fit</button>
      {path && <button type="button" className="crop-open" disabled={!state}
        onClick={() => setEditing(true)}>Crop &amp; Rotate</button>}
      {recipe && !stale && <button type="button" aria-pressed={compare}
        onClick={() => setCompare(!compare)}>{compare ? "Show edit" : "Show original"}</button>}
    </div>
    {(warning || stale) && <div role="alert" className="crop-error">
      {warning || "Image dimensions changed. Showing the original. Apply a new crop to replace the saved one."}
    </div>}
    <PhotoSurface key={String(compare)} ref={view} photo={photo} edit={compare ? original(size) : edit} />
  </>;
}
