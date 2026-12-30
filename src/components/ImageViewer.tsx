import { useEffect, useRef, useState, type ReactNode } from "react";
import "pixi.js/unsafe-eval";
import { Application, Sprite, Texture } from "pixi.js";
import { errorMessage, readCrop, readImageUrl, saveCrop } from "../backend";
import { original, renderCrop, type CropState, type EditInput, type Recipe } from "../crop";
import { EditDialog } from "./EditDialog";
import { PhotoSurface, type Photo, type ViewControls } from "./PhotoSurface";

type ImageViewerProps = {
  src: string | null;
  path?: string;
  onEditReady?: () => void;
  onExported: (name: string, path: string) => void;
  error: string | null;
  canGoPrevious?: boolean;
  canGoNext?: boolean;
  onPrevious?: () => void;
  onNext?: () => void;
};

function ViewerButton({ label, onClick, disabled, children }: {
  label: string;
  onClick?: () => void;
  disabled?: boolean;
  children: ReactNode;
}) {
  return (
    <button type="button" className="viewer-icon" title={label} aria-label={label}
      onClick={onClick} disabled={disabled}>
      <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor"
        strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        {children}
      </svg>
    </button>
  );
}

function makePhoto(app: Application, image: HTMLImageElement): Photo {
  const width = image.naturalWidth, height = image.naturalHeight;
  const gl = "gl" in app.renderer ? app.renderer.gl : null;
  const max = gl?.getParameter(gl.MAX_TEXTURE_SIZE) ?? 4096;
  if (width > max || height > max) {
    throw new Error(`This photo is too large to display (${width}×${height}).`);
  }
  const sprite = new Sprite(Texture.from(image));
  sprite.anchor.set(0.5);
  return { app, sprite, image, size: { width, height } };
}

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
      try {
        const loaded = makePhoto(app, image);
        sprite = loaded.sprite;
        setPhoto({ src, ...loaded });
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
  src, path, onEditReady, onExported, error, canGoPrevious, canGoNext, onPrevious, onNext,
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
    <ViewerButton label="Previous" onClick={onPrevious} disabled={!canGoPrevious}>
      <path d="M10 3 5 8l5 5" />
    </ViewerButton>
    <ViewerButton label="Next" onClick={onNext} disabled={!canGoNext}>
      <path d="m6 3 5 5-5 5" />
    </ViewerButton>
  </>;
  return (
    <div className="jpeg-viewer-shell">
      {!shownError && photo
        ? <LoadedViewer key={src} photo={photo} path={path} onEditReady={onEditReady}
            onExported={onExported}>{navigation}</LoadedViewer>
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

function LoadedViewer({ photo, path, onEditReady, onExported, children }: {
  onEditReady?: () => void;
  onExported: ImageViewerProps["onExported"];
  photo: Photo; path?: string; children: ReactNode;
}) {
  type InputRequest = { settings: CropState; selected: EditInput };
  const [request, setRequest] = useState<InputRequest | null>(null);
  const [editing, setEditing] = useState<(InputRequest & { photo: Photo }) | null>(null);
  const input = editing?.photo;
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const view = useRef<ViewControls>(null);

  async function openEditor() {
    if (!path || pending) return;
    setPending(true);
    setError("");
    try {
      const state = await readCrop(path);
      const selected = state.inputs.find(item => item.path === state.sourcePath);
      if (!selected) throw new Error("The input image is unavailable.");
      setRequest({ settings: state, selected });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setPending(false);
    }
  }

  // Consume a menu request once the matching preview has decoded, even
  // when the user requested Edit on the already displayed tree row.
  const handled = useRef(false);
  useEffect(() => {
    if (onEditReady && !handled.current) {
      onEditReady();
      void openEditor();
    }
    handled.current = !!onEditReady;
  }, [onEditReady]);

  // Keep the draft and last working texture until the next JPEG has decoded.
  useEffect(() => {
    if (!request) return;
    let active = true;
    const { selected } = request;
    async function load() {
      if (selected.path === path) return photo;
      const url = await readImageUrl(selected.path, selected.revision);
      if (!active) return;
      const image = new Image();
      image.crossOrigin = "anonymous";
      image.src = url;
      await image.decode();
      if (active) return makePhoto(photo.app, image);
    }
    void load().then(loaded => {
      if (active && loaded) setEditing({ ...request, photo: loaded });
    }, err => {
      if (active) setError(errorMessage(err));
    }).finally(() => { if (active) setRequest(null); });
    return () => { active = false; };
  }, [request, path, photo]);

  useEffect(() => () => {
    if (input && input !== photo && !input.sprite.destroyed) {
      input.sprite.destroy({ texture: true, textureSource: true });
    }
  }, [input, photo]);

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

  async function save(next: Recipe, profile: string) {
    if (!path || !editing || !input || pending || request) return;
    setPending(true);
    setError("");
    try {
      const jpeg = await renderCrop(input.image, next);
      const saved = await saveCrop(path, editing.selected.revision, profile, next, jpeg);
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
    const { settings, selected } = editing;
    const { recipe } = settings;
    const { size } = input;
    const stale = recipe && selected.path === settings.sourcePath && (recipe.size[0] !== size.width || recipe.size[1] !== size.height);
    const initial = recipe && !stale
      ? { degrees: recipe.steps[0].degrees, crop: recipe.steps[1] }
      : original(size);
    return <EditDialog settings={settings} photo={input} initial={initial} selected={selected}
      loading={request?.selected} onInputChange={next => {
        setError("");
        setRequest({ settings, selected: next });
      }}
      saving={pending} error={error || (stale ? "Image dimensions changed. Choose a new crop." : "")}
      onProfileChange={() => setError("")} onSave={save} onClose={() => { setRequest(null); setEditing(null); setError(""); }} />;
  }

  return <>
    <div className="viewer-toolbar">
      {children}
      <ViewerButton label="Zoom in" onClick={() => view.current?.zoomBy(1.15)}>
        <circle cx="6.5" cy="6.5" r="5" />
        <path d="m10 10 4.5 4.5M4.5 6.5h4m-2-2v4" />
      </ViewerButton>
      <ViewerButton label="Zoom out" onClick={() => view.current?.zoomBy(1 / 1.15)}>
        <circle cx="6.5" cy="6.5" r="5" />
        <path d="m10 10 4.5 4.5M4.5 6.5h4" />
      </ViewerButton>
      <ViewerButton label="Fit" onClick={() => view.current?.fit()}>
        <path d="M5 2H1.5v3.5M11 2h3.5v3.5M5 14H1.5v-3.5M11 14h3.5v-3.5" />
        <rect x="4.5" y="5.5" width="7" height="5" rx=".5" strokeWidth="1" />
      </ViewerButton>
      {path && <button type="button" className="crop-open" disabled={pending || !!request}
        onClick={openEditor}>{pending || request ? "Opening original…" : "Edit"}</button>}
    </div>
    {error && <div role="alert" className="crop-error">{error}</div>}
    <PhotoSurface ref={view} photo={photo} />
  </>;
}
