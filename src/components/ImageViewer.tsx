import { useEffect, useRef, useState, type ReactNode } from "react";
import "pixi.js/unsafe-eval";
import { Application, Sprite, Texture } from "pixi.js";
import { errorMessage, readCrop, readImageUrl, saveCrop } from "../backend";
import { original, renderCrop, type CropState, type Recipe } from "../crop";
import { CropDialog } from "./CropDialog";
import { PhotoSurface, type Photo, type ViewControls } from "./PhotoSurface";

type ImageViewerProps = {
  src: string | null;
  path?: string;
  onExported: (name: string, path: string) => void;
  error: string | null;
  canGoPrevious?: boolean;
  canGoNext?: boolean;
  onPrevious?: () => void;
  onNext?: () => void;
};

function usePhoto(app: Application | null, src: string | null) {
  const [photo, setPhoto] = useState<(Photo & { src: string }) | null>(null);
  const [decodeError, setDecodeError] = useState<string | null>(null);

  useEffect(() => {
    setPhoto(null);
    setDecodeError(null);
    if (!app || !src) return;
    const image = new Image();
    let sprite: Sprite | undefined;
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
        setPhoto({ src, app, sprite, image, size: { width, height } });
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
        sprite.destroy({ texture: true, textureSource: true });
      }
    };
  }, [app, src]);

  return { photo: photo?.src === src ? photo : null, decodeError };
}

export function ImageViewer({
  src, path, onExported, error, canGoPrevious, canGoNext, onPrevious, onNext,
}: ImageViewerProps) {
  const [app, setApp] = useState<Application | null>(null);
  const { photo, decodeError } = usePhoto(app, src);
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

  const shownError = error ?? initError ?? decodeError;
  const navigation = <>
    <button type="button" onClick={onPrevious} disabled={!canGoPrevious}>Previous</button>
    <button type="button" onClick={onNext} disabled={!canGoNext}>Next</button>
  </>;
  return (
    <div className="jpeg-viewer-shell">
      {!shownError && photo
        ? <LoadedViewer key={src} photo={photo} path={path} onExported={onExported}>{navigation}</LoadedViewer>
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

function LoadedViewer({ photo, path, onExported, children }: {
  onExported: ImageViewerProps["onExported"];
  photo: Photo; path?: string; children: ReactNode;
}) {
  const [editing, setEditing] = useState<(CropState & { sourceUrl: string | null }) | null>(null);
  const originalPhoto = usePhoto(photo.app, editing?.sourceUrl ?? null);
  const input = editing?.sourceUrl ? originalPhoto.photo : photo;
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const view = useRef<ViewControls>(null);

  async function openEditor() {
    if (!path || pending) return;
    setPending(true);
    setError("");
    try {
      const state = await readCrop(path);
      const sourceUrl = state.sourcePath === path ? null : await readImageUrl(state.sourcePath, state.revision);
      setEditing({ ...state, sourceUrl });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setPending(false);
    }
  }

  useEffect(() => {
    if (originalPhoto.decodeError) {
      setEditing(null);
      setError(originalPhoto.decodeError);
    }
  }, [originalPhoto.decodeError]);

  useEffect(() => {
    if (editing && input) return;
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
  }, [editing, input]);

  async function save(next: Recipe) {
    if (!path || !editing || !input || pending) return;
    setPending(true);
    setError("");
    try {
      const jpeg = await renderCrop(input.image, next);
      const saved = await saveCrop(path, editing.revision, next, jpeg);
      if (!saved) return;
      setEditing(null);
      onExported(saved.exported, saved.exportedPath);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setPending(false);
    }
  }

  if (editing && input && path) {
    const { recipe, source } = editing;
    const { size } = input;
    const stale = recipe && (recipe.size[0] !== size.width || recipe.size[1] !== size.height);
    const initial = recipe && !stale
      ? { degrees: recipe.steps[0].degrees, crop: recipe.steps[1] }
      : original(size);
    return <CropDialog path={editing.sourcePath} outputName={editing.outputName} photo={input} source={source} initial={initial}
      saving={pending} error={error || (stale ? "Image dimensions changed. Choose a new crop." : "")}
      onSave={save} onClose={() => { setEditing(null); setError(""); }} />;
  }

  return <>
    <div className="viewer-toolbar">
      {children}
      <button type="button" onClick={() => view.current?.zoomBy(1.15)}>Zoom in</button>
      <button type="button" onClick={() => view.current?.zoomBy(1 / 1.15)}>Zoom out</button>
      <button type="button" onClick={() => view.current?.fit()}>Fit</button>
      {path && <button type="button" className="crop-open" disabled={pending || !!editing}
        onClick={openEditor}>{pending || editing ? "Opening original…" : "Crop & Rotate"}</button>}
    </div>
    {error && <div role="alert" className="crop-error">{error}</div>}
    <PhotoSurface ref={view} photo={photo} />
  </>;
}
