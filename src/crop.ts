// Image pixels after EXIF orientation. Origin is the top left of the
// bounding box after clockwise rotation about the image center.
export type Size = { width: number; height: number };
export type Rect = Size & { x: number; y: number };
export type Crop = Rect & { aspectRatio: string };
export type Edit = { degrees: number; crop: Crop };
export type Recipe = {
  source: string;
  size: [number, number];
  steps: [{ op: "rotate"; degrees: number }, Crop & { op: "crop" }];
};
export type EditInput = { source: string; path: string; name: string; revision: string };
export type CropState = {
  sourcePath: string;
  inputs: EditInput[];
  profile: string;
  outputName: string;
  settingsName: string;
  recipe: Recipe | null;
};

export const ratios = ["free", "original", "1:1", "3:2", "2:3", "4:3", "3:4", "16:9", "9:16"];
export const handles = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

export function original({ width, height }: Size): Edit {
  return { degrees: 0, crop: { x: 0, y: 0, width, height, aspectRatio: "free" } };
}

export function asRecipe(source: string, size: Size, edit: Edit): Recipe | null {
  const { degrees, crop } = edit;
  if (!degrees && crop.aspectRatio === "free" && Math.abs(crop.width - size.width) < 1e-6 &&
      Math.abs(crop.height - size.height) < 1e-6) return null;
  return {
    source,
    size: [size.width, size.height],
    steps: [{ op: "rotate", degrees }, { op: "crop", ...crop }],
  };
}

function axes(degrees: number) {
  if (degrees % 90 === 0) {
    const turn = ((degrees / 90) % 4 + 4) % 4;
    const cos = [1, 0, -1, 0][turn], sin = [0, 1, 0, -1][turn];
    return { cos, sin, c: Math.abs(cos), s: Math.abs(sin) };
  }
  const rad = degrees * Math.PI / 180;
  const cos = Math.cos(rad), sin = Math.sin(rad);
  return { cos, sin, c: Math.abs(cos), s: Math.abs(sin) };
}

export function bounds(size: Size, degrees: number): Size {
  const { c, s } = axes(degrees);
  return {
    width: size.width * c + size.height * s,
    height: size.width * s + size.height * c,
  };
}

export function quarterTurn(size: Size, edit: Edit, clockwise: boolean): Edit {
  const box = bounds(size, edit.degrees);
  const { x, y, width, height, aspectRatio } = edit.crop;
  return {
    degrees: (edit.degrees + (clockwise ? 90 : 270)) % 360,
    crop: {
      x: clockwise ? box.height - y - height : y,
      y: clockwise ? x : box.width - x - width,
      width: height, height: width,
      aspectRatio: aspectRatio.split(":").reverse().join(":"),
    },
  };
}

// Inverse-rotate the crop center and project its half-extents onto each
// image axis. A nonnegative margin means all four corners are inside.
function margins(size: Size, degrees: number, rect: Rect) {
  const { cos, sin, c, s } = axes(degrees);
  const box = bounds(size, degrees);
  const x = rect.x + (rect.width - box.width) / 2;
  const y = rect.y + (rect.height - box.height) / 2;
  return [
    size.width - 2 * Math.abs(x * cos + y * sin) - c * rect.width - s * rect.height,
    size.height - 2 * Math.abs(y * cos - x * sin) - s * rect.width - c * rect.height,
  ];
}

export function inside(size: Size, degrees: number, rect: Rect) {
  return margins(size, degrees, rect).every(m => m >= -1e-7);
}

export function straighten(size: Size, base: Edit, degrees: number): Edit {
  const before = bounds(size, base.degrees);
  const after = bounds(size, degrees);
  const { cos, sin } = axes(degrees - base.degrees);
  const { width, height } = base.crop;
  const dx = base.crop.x + (width - before.width) / 2;
  const dy = base.crop.y + (height - before.height) / 2;
  const x = after.width / 2 + dx * cos - dy * sin;
  const y = after.height / 2 + dx * sin + dy * cos;
  const [availableW, availableH] = margins(size, degrees, { x, y, width: 0, height: 0 });
  const { c, s } = axes(degrees);
  const k = Math.min(1, availableW / (c * width + s * height), availableH / (s * width + c * height));
  const crop = { ...base.crop, width: width * k, height: height * k };
  return { degrees, crop: { ...crop, x: x - crop.width / 2, y: y - crop.height / 2 } };
}

export function preset(size: Size, edit: Edit, aspectRatio: string): Edit {
  if (aspectRatio === "free") return { ...edit, crop: { ...edit.crop, aspectRatio } };
  const box = bounds(size, edit.degrees);
  const swapped = Math.round(edit.degrees / 90) % 2;
  const sourceRatio = swapped ? [size.height, size.width] : [size.width, size.height];
  const [w, h] = aspectRatio === "original" ? sourceRatio : aspectRatio.split(":").map(Number);
  const { c, s } = axes(edit.degrees);
  const k = Math.min(size.width / (c * w + s * h), size.height / (s * w + c * h));
  const width = w * k, height = h * k;
  return { ...edit, crop: { aspectRatio, width, height, x: (box.width - width) / 2, y: (box.height - height) / 2 } };
}

// Keep the same framing across different resolutions of the same photo.
// A different aspect ratio requires a fresh fit to avoid cropping outside it.
export function reframe(edit: Edit, from: Size, to: Size): Edit {
  const { crop, degrees } = edit;
  if (from.width * to.height === from.height * to.width) {
    const k = to.width / from.width;
    return { degrees, crop: { ...crop, x: crop.x * k, y: crop.y * k,
      width: crop.width * k, height: crop.height * k } };
  }
  if (crop.aspectRatio === "free") return straighten(to, original(to), degrees);
  return preset(to, edit, crop.aspectRatio);
}

export function drag(size: Size, edit: Edit, handle: string, dx: number, dy: number, minimum: number): Crop {
  const r = edit.crop;
  const box = bounds(size, edit.degrees);
  let dw = 0, dh = 0;
  if (handle === "move") {
    dx = Math.min(box.width - r.width - r.x, Math.max(-r.x, dx));
    dy = Math.min(box.height - r.height - r.y, Math.max(-r.y, dy));
  } else {
    const hx = handle.includes("w") ? -1 : handle.includes("e") ? 1 : 0;
    const hy = handle.includes("n") ? -1 : handle.includes("s") ? 1 : 0;
    if (r.aspectRatio === "free") {
      const roomX = hx < 0 ? r.x : box.width - r.width - r.x;
      const roomY = hy < 0 ? r.y : box.height - r.height - r.y;
      dw = Math.min(roomX, Math.max(Math.min(minimum, r.width) - r.width, dx * hx));
      dh = Math.min(roomY, Math.max(Math.min(minimum, r.height) - r.height, dy * hy));
    } else {
      // Project pointer motion onto the diagonal, or onto the one active axis.
      const vx = hx * r.width, vy = hy * r.height;
      const minChange = Math.min(0, minimum / Math.min(r.width, r.height) - 1);
      const k = Math.max(minChange, (dx * vx + dy * vy) / (vx * vx + vy * vy));
      dw = r.width * k;
      dh = r.height * k;
    }
    dx = dw * (hx - 1) / 2;
    dy = dh * (hy - 1) / 2;
  }
  const at = (t: number) => ({
    ...r, x: r.x + dx * t, y: r.y + dy * t, width: r.width + dw * t, height: r.height + dh * t,
  });
  // Along the drag segment the set of valid rectangles is an interval.
  if (inside(size, edit.degrees, at(1))) return at(1);
  let lo = 0, hi = 1;
  for (let i = 0; i < 32; i++) {
    const mid = (lo + hi) / 2;
    if (inside(size, edit.degrees, at(mid))) lo = mid;
    else hi = mid;
  }
  return at(lo);
}

// Use the same decoded, EXIF-oriented source as Pixi. The displayed canvas
// includes pan and zoom, so it cannot supply the full-resolution JPEG.
export async function renderCrop(image: HTMLImageElement, recipe: Recipe): Promise<ArrayBuffer> {
  const [w, h] = recipe.size;
  const [{ degrees }, crop] = recipe.steps;
  const box = bounds({ width: w, height: h }, degrees);
  const width = Math.round(crop.width), height = Math.round(crop.height);
  if (!width || !height) throw new Error("Select at least one pixel in each direction.");
  const canvas = new OffscreenCanvas(width, height);
  // Prefer CPU rasterization for export, as in the headless renderer.
  const ctx = canvas.getContext("2d", { alpha: false, willReadFrequently: true });
  if (!ctx) throw new Error("Could not create an image for export.");
  try {
    ctx.fillStyle = "white";
    ctx.fillRect(0, 0, width, height);
    ctx.scale(width / crop.width, height / crop.height);
    ctx.translate(box.width / 2 - crop.x, box.height / 2 - crop.y);
    ctx.rotate(degrees * Math.PI / 180);
    ctx.drawImage(image, -w / 2, -h / 2, w, h);
    const jpeg = await canvas.convertToBlob({ type: "image/jpeg", quality: 0.95 });
    return await jpeg.arrayBuffer();
  } finally {
    canvas.width = canvas.height = 0;
  }
}
