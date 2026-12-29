import { type Ref, useImperativeHandle, useLayoutEffect, useRef, useState, type PointerEvent } from "react";
import type { Application, Graphics, Sprite } from "pixi.js";
import { bounds, drag, handles, type Edit, type Size } from "../crop";

export type Photo = {
  app: Application;
  sprite: Sprite;
  image: HTMLImageElement;
  mask: Graphics;
  size: Size;
};

export type ViewControls = { fit: () => void; zoomBy: (factor: number) => void };

type Props = {
  ref?: Ref<ViewControls>;
  photo: Photo;
  edit: Edit;
  onEdit?: (edit: Edit) => void;
};

// The viewer and modal take turns hosting the same canvas and texture.
export function PhotoSurface({ photo, edit, onEdit, ref }: Props) {
  const { app, sprite, mask, size } = photo;
  const host = useRef<HTMLDivElement>(null);
  const [screen, setScreen] = useState({ width: 1, height: 1 });
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const gesture = useRef<((dx: number, dy: number) => void) | null>(null);
  const { crop, degrees } = edit;
  const box = bounds(size, degrees);
  const frame = onEdit ? { ...box, x: 0, y: 0 } : crop;
  const padding = onEdit ? 40 : 0;
  const fit = Math.min(Math.max(1, screen.width - padding) / frame.width,
    Math.max(1, screen.height - padding) / frame.height);
  const scale = fit * zoom;
  const left = screen.width / 2 + pan.x - (frame.x + frame.width / 2) * scale;
  const top = screen.height / 2 + pan.y - (frame.y + frame.height / 2) * scale;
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
      app.canvas.remove();
    };
  }, [app]);

  useLayoutEffect(() => {
    sprite.angle = degrees;
    sprite.scale.set(scale);
    sprite.position.set(left + box.width * scale / 2, top + box.height * scale / 2);
    if (!onEdit && (crop.width < box.width || crop.height < box.height)) {
      mask.clear().rect(x, y, width, height).fill(0xffffff);
      sprite.mask = mask;
    } else {
      sprite.mask = null;
      mask.clear();
    }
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
