import { useEffect, useRef } from "react";
import type { Histogram } from "../types";

type HistogramViewProps = {
  histogram: Histogram | null;
  error: string | null;
  loading: boolean;
};

function drawChannel(
  ctx: CanvasRenderingContext2D,
  values: number[],
  color: string,
  max: number,
  width: number,
  height: number,
) {
  ctx.beginPath();
  ctx.strokeStyle = color;
  ctx.lineWidth = 1;
  for (let index = 0; index < values.length; index += 1) {
    const x = (index / 255) * (width - 1);
    const y = height - (values[index] / max) * (height - 2) - 1;
    if (index === 0) {
      ctx.moveTo(x, y);
    } else {
      ctx.lineTo(x, y);
    }
  }
  ctx.stroke();
}

export function HistogramView({ histogram, error, loading }: HistogramViewProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !histogram) {
      return;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      return;
    }
    const width = canvas.width;
    const height = canvas.height;
    ctx.clearRect(0, 0, width, height);
    ctx.fillStyle = "#1b1b1b";
    ctx.fillRect(0, 0, width, height);
    const max = Math.max(
      1,
      ...histogram.red,
      ...histogram.green,
      ...histogram.blue,
      ...histogram.luminance,
    );
    drawChannel(ctx, histogram.luminance, "#8a8a8a", max, width, height);
    drawChannel(ctx, histogram.red, "#e05555", max, width, height);
    drawChannel(ctx, histogram.green, "#55c055", max, width, height);
    drawChannel(ctx, histogram.blue, "#5590e0", max, width, height);
  }, [histogram]);

  return (
    <div className="histogram">
      <div className="histogram-label">Histogram</div>
      {loading ? <p className="placeholder">Loading histogram…</p> : null}
      {error ? <p className="thumb-error">{error}</p> : null}
      {!loading && !error ? (
        <canvas ref={canvasRef} className="histogram-canvas" width={256} height={72} />
      ) : null}
    </div>
  );
}
