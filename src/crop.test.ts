import { expect, it } from "vitest";
import { asRecipe, bounds, drag, handles, inside, original, preset, quarterTurn, ratios, reframe, straighten } from "./crop";

const size = { width: 640, height: 360 };

it("keeps an off-center selection on the same pixels through quarter turns", () => {
  const start = { degrees: 0, crop: { x: 120, y: 30, width: 150, height: 100, aspectRatio: "3:2" } };
  const right = quarterTurn(size, start, true);
  expect(right.crop).toEqual({ x: 230, y: 120, width: 100, height: 150, aspectRatio: "2:3" });
  expect(quarterTurn(size, right, false)).toEqual(start);
  expect(quarterTurn(size, start, false).degrees).toBe(270);
  expect(asRecipe("jpg", size, original(size))).toBeNull();
  expect(asRecipe("ARW.jpg", size, right)?.steps[0]).toEqual({ op: "rotate", degrees: 90 });
});

it("resizes around the opposite anchor and moves within the image", () => {
  const full = original(size);
  const crop = drag(size, full, "nw", 140, 50, 20);
  expect(crop).toMatchObject({ x: 140, y: 50, width: 500, height: 310 });
  expect(drag(size, { ...full, crop }, "move", -600, 800, 20))
    .toMatchObject({ x: 0, y: 50, width: 500, height: 310 });
  const square = preset(size, full, "1:1");
  expect(square.crop).toMatchObject({ x: 140, y: 0, width: 360, height: 360 });
  expect(drag(size, square, "w", 60, 0, 20))
    .toMatchObject({ x: 200, y: 30, width: 300, height: 300 });
});

it("keeps every handle inside the rotated image, including near 45 degrees", () => {
  for (const degrees of [0, 1, 44.9, 45, 90, 127, 180, 270, 345]) {
    const tilted = straighten(size, original(size), degrees);
    expect(inside(size, degrees, tilted.crop)).toBe(true);
    for (const ratio of ratios) {
      const edit = preset(size, tilted, ratio);
      expect(inside(size, degrees, edit.crop)).toBe(true);
      for (const handle of [...handles, "move"]) {
        for (const delta of [500, -500]) {
          const r = drag(size, edit, handle, delta, -delta, 16);
          expect(inside(size, degrees, r)).toBe(true);
          expect(Math.min(r.width, r.height)).toBeGreaterThan(0);
          if (ratio !== "free") expect(r.width / r.height).toBeCloseTo(edit.crop.width / edit.crop.height);
        }
      }
    }
  }
  expect(bounds(size, 90).width).toBeCloseTo(size.height);
});

it("keeps relative framing across JPEG resolutions and fits a different aspect ratio", () => {
  const edit = { degrees: 90, crop: { x: 25, y: 145, width: 250, height: 250, aspectRatio: "1:1" } };
  const half = reframe(edit, size, { width: 320, height: 180 });
  expect(half).toEqual({ degrees: 90, crop: { x: 12.5, y: 72.5, width: 125, height: 125, aspectRatio: "1:1" } });
  const different = { width: 300, height: 400 };
  const square = reframe(edit, size, different);
  expect(square.degrees).toBe(90);
  expect(square.crop).toMatchObject({ width: 300, height: 300, aspectRatio: "1:1" });
  expect(inside(different, square.degrees, square.crop)).toBe(true);
});
