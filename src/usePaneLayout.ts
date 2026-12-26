import { useState, useCallback, useEffect, useRef, type PointerEvent as ReactPointerEvent } from "react";
import { saveShellState, errorMessage, DEFAULT_PANE_SIZES, desktopAvailable, type PaneSizes } from "./backend";
const MIN_PANE_WIDTH = 140;
const MIN_CENTER_WIDTH = 220;
const SPLITTER_WIDTH = 5;

export function clampPaneSizes(sizes: PaneSizes, windowWidth: number): PaneSizes {
  const available = Math.max(
    MIN_PANE_WIDTH * 2,
    windowWidth - MIN_CENTER_WIDTH - SPLITTER_WIDTH * 2,
  );
  let fileTreeWidth = Math.max(MIN_PANE_WIDTH, sizes.fileTreeWidth);
  let infoPanelWidth = Math.max(MIN_PANE_WIDTH, sizes.infoPanelWidth);
  if (fileTreeWidth + infoPanelWidth > available) {
    const overflow = fileTreeWidth + infoPanelWidth - available;
    const treeShare = fileTreeWidth / (fileTreeWidth + infoPanelWidth);
    fileTreeWidth = Math.max(MIN_PANE_WIDTH, fileTreeWidth - overflow * treeShare);
    infoPanelWidth = Math.max(MIN_PANE_WIDTH, available - fileTreeWidth);
  }
  return { fileTreeWidth, infoPanelWidth };
}


export function usePaneLayout(ready: boolean, currentFolder: string, notify: (message:string, error?:boolean) => void) {
  const [paneSizes, setPaneSizes] = useState<PaneSizes>(DEFAULT_PANE_SIZES);
  const paneSizesRef = useRef(paneSizes);
  const dragRef = useRef<{
    pane: "tree" | "info";
    startX: number;
    startTree: number;
    startInfo: number;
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

  function onSplitterPointerDown(
    pane: "tree" | "info",
    event: ReactPointerEvent<HTMLDivElement>,
  ) {
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = {
      pane,
      startX: event.clientX,
      startTree: paneSizes.fileTreeWidth,
      startInfo: paneSizes.infoPanelWidth,
    };
  }

  function onSplitterPointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = dragRef.current;
    if (!drag) {
      return;
    }
    const delta = event.clientX - drag.startX;
    const next =
      drag.pane === "tree"
        ? {
            fileTreeWidth: drag.startTree + delta,
            infoPanelWidth: drag.startInfo,
          }
        : {
            fileTreeWidth: drag.startTree,
            infoPanelWidth: drag.startInfo - delta,
          };
    setPaneSizes(clampPaneSizes(next, window.innerWidth));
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


  return { paneSizes, setPaneSizes, onSplitterPointerDown, onSplitterPointerMove, onSplitterPointerUp };
}
