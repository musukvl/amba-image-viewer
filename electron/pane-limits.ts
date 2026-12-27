// The renderer and persisted shell settings must accept the same widths.
export const MIN_PANE_WIDTH = 140;
export const MAX_PANE_WIDTH = 720;

export function paneWidth(width: number, maximum = MAX_PANE_WIDTH) {
  return Math.max(MIN_PANE_WIDTH, Math.min(maximum, width));
}
