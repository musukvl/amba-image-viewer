import { type Ref, useImperativeHandle, useLayoutEffect, useRef, useState, type PointerEvent } from "react";
import type { Application, Sprite } from "pixi.js";
import { bounds, drag, handles, original, type Edit, type Size } from "../crop";

export type Photo = {
  app: Application;
  sprite: Sprite;
  image: HTMLImageElement;
  size: Size;
};

export type ViewControls = { fit: () => void; zoomBy: (factor: number) => void };

type Props = {
  ref?: Ref<ViewControls>;
  photo: Photo;
} & (
  | { edit?: never; onEdit?: never }
  | { edit: Edit; onEdit: (edit: Edit) => void }
);

// The viewer and editor share a canvas. Only attach the active image.
export function PhotoSurface({ photo, edit, onEdit, ref }: Props) {
  const { app, sprite, size } = photo;
  const host = useRef<HTMLDivElement>(null);
  const [screen, setScreen] = useState({ width: 1, height: 1 });
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const gesture = useRef<((dx: number, dy: number) => void) | null>(null);
  const { crop, degrees } = edit ?? original(size);
  const box = bounds(size, degrees);
  const padding = onEdit ? 40 : 0;
  const fit = Math.min(Math.max(1, screen.width - padding) / box.width,
    Math.max(1, screen.height - padding) / box.height);
  const scale = fit * zoom;
  const left = screen.width / 2 + pan.x - box.width * scale / 2;
  const top = screen.height / 2 + pan.y - box.height * scale / 2;
  const x = left + crop.x * scale, y = top + crop.y * scale;
  const width = crop.width * scale, height = crop.height * scale;

  function resetView() {
    setPan({ x: 0, y: 0 });
    setZoom(1);
  }

  function zoomBy(factor: number) {
    // Tiny icons may already exceed 1600% when fitted.
    const min = Math.min(0.05 / fit, 0.25);
    const max = Math.max(16 / fit, 4);
    setZoom(previous => Math.max(min, Math.min(max, previous * factor)));
  }

  useImperativeHandle(ref, () => ({ fit: resetView, zoomBy }));

  useLayoutEffect(() => {
    const node = host.current!;
    app.stage.addChild(sprite);
    node.appendChild(app.canvas);
    const resize = () => {
      const width = node.clientWidth, height = node.clientHeight;
      if (!width || !height) return;
      app.renderer.resize(width, height);
      setScreen({ width, height });
      resetView();
    };
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(node);
    return () => {
      observer.disconnect();
      app.stage.removeChild(sprite);
      app.canvas.remove();
    };
  }, [app, sprite]);

  useLayoutEffect(() => {
    sprite.angle = degrees;
    sprite.scale.set(scale);
    sprite.position.set(screen.width / 2 + pan.x, screen.height / 2 + pan.y);
  });

  function start(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0 || !event.isPrimary) return;
    const handle = (event.target as HTMLElement).closest<HTMLElement>("[data-handle]")?.dataset.handle;
    if (onEdit && !handle) return;
    const { clientX, clientY } = event;
    event.currentTarget.setPointerCapture(event.pointerId);
    gesture.current = (x, y) => {
      const dx = x - clientX, dy = y - clientY;
      if (onEdit && handle) {
        onEdit({ degrees, crop: drag(size, edit, handle, dx / scale, dy / scale, 24 / scale) });
      } else {
        setPan({ x: pan.x + dx, y: pan.y + dy });
      }
    };
  }

  return (
    <div className="jpeg-viewer" ref={host} onPointerDown={start}
      onPointerMove={event => {
        if (event.currentTarget.hasPointerCapture(event.pointerId)) gesture.current?.(event.clientX, event.clientY);
      }}
      onLostPointerCapture={() => { gesture.current = null; }}
      onWheel={onEdit ? undefined : event => zoomBy(event.deltaY < 0 ? 1.1 : 1 / 1.1)}
    >
      {onEdit ? (
        <div className="crop-frame" data-handle="move" style={{ left: x, top: y, width, height }}>
          {handles.map(handle => <span key={handle} data-handle={handle} />)}
        </div>
      ) : <div className="viewer-zoom">{Math.round(scale * 100)}%</div>}
    </div>
  );
}
