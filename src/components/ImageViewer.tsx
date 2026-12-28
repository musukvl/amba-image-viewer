import {
  PointerEvent as ReactPointerEvent,
  useEffect,
  useRef,
  useState,
  type WheelEvent as ReactWheelEvent,
} from "react";
import "pixi.js/unsafe-eval";
import { Application, Sprite, Texture } from "pixi.js";

type ImageViewerProps = {
  src: string | null;
  error: string | null;
  canGoPrevious?: boolean;
  canGoNext?: boolean;
  onPrevious?: () => void;
  onNext?: () => void;
};

export function ImageViewer({
  src,
  error,
  canGoPrevious = false,
  canGoNext = false,
  onPrevious,
  onNext,
}: ImageViewerProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const appRef = useRef<Application | null>(null);
  const spriteRef = useRef<Sprite | null>(null);
  const [scale, setScale] = useState(1);
  const [appReady, setAppReady] = useState(false);
  const [readySrc, setReadySrc] = useState<string | null>(null);
  const imageReady = Boolean(src && readySrc === src);
  const [decodeError, setDecodeError] = useState<string | null>(null);
  const [initError, setInitError] = useState<string | null>(null);
  const scaleRef = useRef(1);
  const panRef = useRef({ x: 0, y: 0 });

  useEffect(() => {
    const host = hostRef.current;
    if (!host) {
      return;
    }
    let disposed = false;
    let started = false;
    const app = new Application();
    setAppReady(false);
    setInitError(null);
    void app
      .init({
        backgroundAlpha: 0,
        antialias: true,
        resizeTo: host,
        preference: "webgl",
        autoDensity: true,
        resolution: window.devicePixelRatio || 1,
      })
      .then(() => {
        started = true;
        if (disposed) {
          app.destroy(true);
          return;
        }
        host.appendChild(app.canvas);
        appRef.current = app;
        setAppReady(true);
      })
      .catch((err: unknown) => {
        if (!disposed) {
          setInitError(
            err instanceof Error ? err.message : "The photo viewer could not start.",
          );
        }
      });
    return () => {
      disposed = true;
      setAppReady(false);
      destroySprite();
      appRef.current = null;
      if (started) {
        app.destroy(true);
      }
      host.replaceChildren();
    };
  }, []);

  useEffect(() => {
    const app = appRef.current;
    if (!appReady || !app) {
      return;
    }
    if (!src) {
      destroySprite(app);
      setDecodeError(null);
      setReadySrc(null);
      return;
    }
    let cancelled = false;
    setDecodeError(null);
    setReadySrc(null);
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.onload = () => {
      if (cancelled || !appRef.current) {
        return;
      }
      const maxSize = maxTextureSize(app.renderer);
      if (image.naturalWidth > maxSize || image.naturalHeight > maxSize) {
        destroySprite(appRef.current);
        setDecodeError(
          `This photo is too large to display (${image.naturalWidth}×${image.naturalHeight}).`,
        );
        setReadySrc(null);
        return;
      }
      destroySprite(appRef.current);
      let texture: Texture;
      try {
        texture = Texture.from(image);
      } catch (err: unknown) {
        setDecodeError(err instanceof Error ? err.message : "Image cannot be displayed.");
        setReadySrc(null);
        return;
      }
      const sprite = new Sprite(texture);
      sprite.anchor.set(0.5);
      appRef.current.stage.addChild(sprite);
      spriteRef.current = sprite;
      fitSprite(appRef.current, sprite);
      scaleRef.current = sprite.scale.x;
      setScale(sprite.scale.x);
      panRef.current = {
        x: appRef.current.screen.width / 2,
        y: appRef.current.screen.height / 2,
      };
      sprite.position.set(panRef.current.x, panRef.current.y);
      setReadySrc(src);
    };
    image.onerror = () => {
      if (!cancelled) {
        destroySprite(appRef.current);
        setDecodeError("Image cannot be decoded.");
        setReadySrc(null);
      }
    };
    image.src = src;
    return () => {
      cancelled = true;
      if (!image.complete) image.removeAttribute("src");
    };
  }, [appReady, src]);

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) {
        return;
      }
      const app = appRef.current;
      const sprite = spriteRef.current;
      if (!app || !sprite || error || decodeError) {
        return;
      }
      if (event.key === "+" || event.key === "=") {
        event.preventDefault();
        zoomBy(1.15);
      } else if (event.key === "-" || event.key === "_") {
        event.preventDefault();
        zoomBy(1 / 1.15);
      } else if (event.key === "0") {
        event.preventDefault();
        fitSprite(app, sprite);
        scaleRef.current = sprite.scale.x;
        setScale(sprite.scale.x);
        panRef.current = { x: app.screen.width / 2, y: app.screen.height / 2 };
        sprite.position.set(panRef.current.x, panRef.current.y);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [decodeError, error]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) {
      return;
    }
    function onWheel(event: WheelEvent) {
      event.preventDefault();
      zoomBy(event.deltaY < 0 ? 1.1 : 1 / 1.1);
    }
    host.addEventListener("wheel", onWheel, { passive: false });
    return () => host.removeEventListener("wheel", onWheel);
  }, [appReady]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host || !appReady) {
      return;
    }
    const observer = new ResizeObserver(() => {
      const app = appRef.current;
      const sprite = spriteRef.current;
      if (!app || !sprite) {
        return;
      }
      fitSprite(app, sprite);
      scaleRef.current = sprite.scale.x;
      setScale(sprite.scale.x);
      panRef.current = { x: app.screen.width / 2, y: app.screen.height / 2 };
      sprite.position.set(panRef.current.x, panRef.current.y);
    });
    observer.observe(host);
    return () => observer.disconnect();
  }, [appReady]);

  function destroySprite(app = appRef.current) {
    const sprite = spriteRef.current;
    if (!sprite) {
      return;
    }
    if (app) {
      app.stage.removeChild(sprite);
    }
    sprite.destroy({ texture: true, textureSource: true });
    spriteRef.current = null;
  }

  function zoomBy(factor: number) {
    const sprite = spriteRef.current;
    const app = appRef.current;
    if (!sprite || !app) return;
    // A fitted icon can already exceed 1600%. Zooming in must never shrink it.
    const fit = fitScale(app, sprite);
    const min = Math.min(0.05, fit / 4);
    const max = Math.max(16, fit * 4);
    const next = Math.min(max, Math.max(min, scaleRef.current * factor));
    scaleRef.current = next;
    sprite.scale.set(next);
    setScale(next);
  }

  function onPointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    const start = { x: event.clientX, y: event.clientY };
    const origin = { ...panRef.current };
    function move(moveEvent: PointerEvent) {
      const sprite = spriteRef.current;
      if (!sprite) {
        return;
      }
      panRef.current = {
        x: origin.x + (moveEvent.clientX - start.x),
        y: origin.y + (moveEvent.clientY - start.y),
      };
      sprite.position.set(panRef.current.x, panRef.current.y);
    }
    function up() {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    }
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function onWheel(event: ReactWheelEvent<HTMLDivElement>) {
    event.preventDefault();
  }

  function fitCurrent() {
    const app = appRef.current;
    const sprite = spriteRef.current;
    if (!app || !sprite) {
      return;
    }
    fitSprite(app, sprite);
    scaleRef.current = sprite.scale.x;
    setScale(sprite.scale.x);
    panRef.current = { x: app.screen.width / 2, y: app.screen.height / 2 };
    sprite.position.set(panRef.current.x, panRef.current.y);
  }

  const shownError = error ?? initError ?? decodeError;
  const loading = !shownError && (!src || !appReady || !imageReady);

  return (
    <div className="jpeg-viewer-shell">
      <div className="viewer-toolbar">
        <button type="button" onClick={onPrevious} disabled={!canGoPrevious}>
          Previous
        </button>
        <button type="button" onClick={onNext} disabled={!canGoNext}>
          Next
        </button>
        <button type="button" onClick={() => zoomBy(1.15)} disabled={Boolean(shownError) || loading}>
          Zoom in
        </button>
        <button type="button" onClick={() => zoomBy(1 / 1.15)} disabled={Boolean(shownError) || loading}>
          Zoom out
        </button>
        <button type="button" onClick={fitCurrent} disabled={Boolean(shownError) || loading}>
          Fit
        </button>
      </div>
      <div
        className="jpeg-viewer"
        ref={hostRef}
        onPointerDown={shownError ? undefined : onPointerDown}
        onWheel={onWheel}
      >
        {shownError ? <div className="viewer-error">{shownError}</div> : null}
        {loading ? (
          <div className="viewer-loading" role="status" aria-live="polite">
            <span className="viewer-spinner" aria-hidden="true" />
            Loading…
          </div>
        ) : null}
        {!shownError && imageReady ? (
          <div className="viewer-zoom">{Math.round(scale * 100)}%</div>
        ) : null}
      </div>
    </div>
  );
}

function maxTextureSize(renderer: Application["renderer"]): number {
  const gl = "gl" in renderer ? renderer.gl : null;
  if (!gl) {
    return 4096;
  }
  const size = gl.getParameter(gl.MAX_TEXTURE_SIZE);
  return typeof size === "number" && size > 0 ? size : 4096;
}

function fitScale(app: Application, sprite: Sprite) {
  const width = sprite.texture.width || 1;
  const height = sprite.texture.height || 1;
  return Math.min(app.screen.width / width, app.screen.height / height);
}

function fitSprite(app: Application, sprite: Sprite) {
  sprite.scale.set(fitScale(app, sprite));
}
