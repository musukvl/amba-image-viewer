import { useState, useCallback, useEffect, useRef, type HTMLAttributes, type PointerEvent as ReactPointerEvent } from "react";
import { saveShellState, errorMessage, DEFAULT_PANE_SIZES, desktopAvailable, type PaneSizes } from "./backend";
import { MAX_PANE_WIDTH, MIN_PANE_WIDTH, paneWidth } from "../electron/pane-limits";

type Pane = "tree" | "info";
const MIN_CENTER_WIDTH = 220;
const SPLITTER_WIDTH = 5;

function availableWidth(windowWidth: number) {
  return Math.max(MIN_PANE_WIDTH * 2, windowWidth - MIN_CENTER_WIDTH - SPLITTER_WIDTH * 2);
}

export function clampPaneSizes(sizes: PaneSizes, windowWidth: number): PaneSizes {
  const available = availableWidth(windowWidth);
  const tree = paneWidth(sizes.fileTreeWidth);
  const info = paneWidth(sizes.infoPanelWidth);
  if (tree + info <= available) return { fileTreeWidth: tree, infoPanelWidth: info };
  // On window resize shrink both panes proportionally, reserving each minimum.
  const fileTreeWidth = paneWidth(Math.round(available * tree / (tree + info)), available - MIN_PANE_WIDTH);
  return { fileTreeWidth, infoPanelWidth: available - fileTreeWidth };
}

function paneLimit(pane: Pane, sizes: PaneSizes) {
  const other = pane === "tree" ? sizes.infoPanelWidth : sizes.fileTreeWidth;
  return Math.min(MAX_PANE_WIDTH, availableWidth(window.innerWidth) - other);
}

function moveSplitter(pane: Pane, sizes: PaneSizes, delta: number): PaneSizes {
  const max = paneLimit(pane, sizes);
  return pane === "tree"
    ? { ...sizes, fileTreeWidth: paneWidth(sizes.fileTreeWidth + delta, max) }
    : { ...sizes, infoPanelWidth: paneWidth(sizes.infoPanelWidth - delta, max) };
}

export function usePaneLayout(ready: boolean, currentFolder: string, notify: (message:string, error?:boolean) => void) {
  const [paneSizes, setPaneSizes] = useState<PaneSizes>(DEFAULT_PANE_SIZES);
  const paneSizesRef = useRef(paneSizes);
  const dragRef = useRef<{
    pane: Pane;
    startX: number;
    start: PaneSizes;
  } | null>(null);
  paneSizesRef.current = paneSizes;

  const persistState = useCallback(async () => {
    if (!currentFolder || !desktopAvailable()) {
      return;
    }
    try {
      await saveShellState(currentFolder, paneSizesRef.current);
    } catch (err: unknown) {
      notify(`Could not save layout: ${errorMessage(err)}`, true);
    }
  }, [currentFolder, notify]);

  useEffect(() => {
    function onResize() {
      setPaneSizes((current) => clampPaneSizes(current, window.innerWidth));
    }
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    if (!ready) {
      return;
    }
    const handle = window.setTimeout(() => {
      void persistState();
    }, 250);
    return () => window.clearTimeout(handle);
  }, [paneSizes, persistState, ready]);

  function splitterProps(pane: Pane): HTMLAttributes<HTMLDivElement> {
    const width = pane === "tree" ? paneSizes.fileTreeWidth : paneSizes.infoPanelWidth;
    return {
      className: "splitter",
      role: "separator",
      tabIndex: 0,
      "aria-controls": pane === "tree" ? "file-tree" : "info-pane",
      "aria-label": pane === "tree" ? "Resize file tree" : "Resize image info and map",
      "aria-orientation": "vertical",
      "aria-valuemin": MIN_PANE_WIDTH,
      "aria-valuemax": paneLimit(pane, paneSizes),
      "aria-valuenow": width,
      "aria-valuetext": width + " pixels",
      onKeyDown(event) {
        if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
        event.preventDefault();
        event.stopPropagation();
        const delta = event.key === "ArrowLeft" ? -10 : 10;
        setPaneSizes(current => moveSplitter(pane, current, delta));
      },
      onKeyUp(event) {
        if (event.key === "ArrowLeft" || event.key === "ArrowRight") void persistState();
      },
      onPointerDown(event) {
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
        dragRef.current = { pane, startX: event.clientX, start: paneSizes };
      },
      onPointerMove(event) {
        const drag = dragRef.current;
        if (drag?.pane === pane) setPaneSizes(moveSplitter(pane, drag.start, event.clientX - drag.startX));
      },
      onPointerUp: onSplitterPointerUp,
      onPointerCancel: onSplitterPointerUp,
    };
  }

  function onSplitterPointerUp(event: ReactPointerEvent<HTMLDivElement>) {
    if (!dragRef.current) {
      return;
    }
    dragRef.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    void persistState();
  }

  return { paneSizes, setPaneSizes, splitterProps };
}
