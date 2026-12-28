import { flushSync } from "react-dom";
import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import {
  desktopAvailable,
  errorMessage,
  onFolderChanged,
  onFolderWatchError,
  onPositionSaved,
  openFolder,
  parentFolder,
  resolveStartupFolder,
  watchFolder,
  type PositionSaved,
} from "./backend";
import { initialSession, sessionReducer, type NavigationTarget } from "./session";
import { openingFolderStatus } from "./status";
import { hasViewerExtension } from "./selection";
import { formatAddress } from "./format";

const SHOW_HIDDEN_KEY = "amba.showHidden";

export function useFolderSession(
  setOperation: (id: string, message: string | null) => void,
  notify: (message: string, error?: boolean) => void,
  onSaved: (saved: PositionSaved) => void,
) {
  const [session, dispatch] = useReducer(sessionReducer, initialSession);
  const {
    folder: { path: currentFolder },
  } = session;
  const active = useRef("");
  const generation = useRef(0);
  const navigationId = useRef(0);
  const navigating = useRef(false);
  const [requestedHidden, setRequestedHidden] = useState(() => localStorage.getItem(SHOW_HIDDEN_KEY) === "true");
  const hidden = useRef(requestedHidden);
  const pendingHidden = useRef(requestedHidden);
  const address = formatAddress(session.folder.location?.displayPath ?? currentFolder);

  const load = useCallback(
    async (
      path: string,
      mode: "address" | "navigate" | "refresh" | "clear" | "parent",
      filter = pendingHidden.current,
      target?: NavigationTarget,
    ) => {
      const navigation = mode === "address" || mode === "navigate" || mode === "parent";
      if (!navigation && (navigating.current || active.current !== path)) return null;
      const id = ++generation.current;
      if (navigation) navigationId.current++;
      navigating.current = navigation;
      pendingHidden.current = filter;
      setRequestedHidden(filter);
      dispatch({ type: "request", generation: id });
      setOperation("folder", openingFolderStatus(path));
      try {
        let folderPath = mode === "parent" ? await parentFolder(path) : path;
        if (mode === "address" && (hasViewerExtension(path) || /\.(jpe?g|arw)$/i.test(path))) {
          // Resolve the parent like a command-line launch. A folder may also end in .png.
          const resolved = await resolveStartupFolder({ lastFolder: null, launchPath: path });
          if (id !== generation.current) return null;
          if (resolved.launchError) throw new Error(resolved.launchError);
          folderPath = resolved.currentFolder;
          if (resolved.selectedPath) {
            target = { path: resolved.selectedPath, mode: "launch", scope: "row" };
            if (resolved.showHidden) {
              filter = pendingHidden.current = true;
              setRequestedHidden(true);
            }
          }
        }
        if (id !== generation.current) return null;
        const folder = await openFolder(folderPath, filter, navigation && folderPath !== active.current);
        if (id !== generation.current) return null;
        active.current = folder.path;
        hidden.current = filter;
        const accept = () => dispatch({
          type: "accept",
          generation: id,
          folder,
          target,
          keep: mode === "refresh",
          showHidden: filter,
        });
        if (navigation) {
          // The address bar releases focus as soon as load resolves. Commit the
          // matching folder and keyboard handlers before accepting shortcuts.
          flushSync(accept);
          notify("");
        } else accept();
        return folder;
      } catch (err) {
        if (id === generation.current) {
          pendingHidden.current = hidden.current;
          setRequestedHidden(hidden.current);
          notify(errorMessage(err), true);
        }
        return null;
      } finally {
        if (id === generation.current) {
          navigating.current = false;
          setOperation("folder", null);
        }
      }
    },
    [notify, setOperation],
  );

  const navigateTo = useCallback(
    (path: string, target?: NavigationTarget, showHidden = pendingHidden.current) =>
      load(path, "navigate", showHidden, target),
    [load],
  );
  const refreshFolder = useCallback(
    (path: string, keep = true) => load(path, keep ? "refresh" : "clear"),
    [load],
  );

  // A watch acknowledgment never owns the folder or the selection.
  useEffect(() => {
    if (!currentFolder || !desktopAvailable()) return;
    let disposed = false;
    let timer: number | undefined;
    const isCurrent = () => !disposed && active.current === currentFolder;
    const stopChange = onFolderChanged((path) => {
      if (!isCurrent() || path !== currentFolder) return;
      window.clearTimeout(timer);
      timer = window.setTimeout(() => void refreshFolder(currentFolder), 120);
    });
    const stopSaved = onPositionSaved((saved) => {
      if (!isCurrent() || saved.folder !== currentFolder) return;
      window.clearTimeout(timer);
      onSaved(saved);
      notify(saved.message || "Position saved");
      void refreshFolder(currentFolder);
    });
    const stopErrors = onFolderWatchError((folder, message) => {
      if (isCurrent() && folder === currentFolder) notify(message, true);
    });
    void watchFolder(currentFolder).catch((err) => {
      if (isCurrent()) notify(errorMessage(err), true);
    });
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      stopChange();
      stopSaved();
      stopErrors();
    };
  }, [currentFolder, refreshFolder, notify, onSaved]);

  return {
    session,
    dispatch,
    captureDestination: (folder: string) => {
      const id = navigationId.current;
      return () => !navigating.current && id === navigationId.current && active.current === folder;
    },
    requestedHidden,
    addressValue: address,
    submitAddress: async (value: string) => Boolean(await load(value === address ? currentFolder : value, "address")),
    navigateTo,
    refreshFolder,
    goUp: () => session.folder.location ? navigateTo(session.folder.location.parent) : load(currentFolder, "parent"),
    setShowHidden: async (value: boolean) => {
      if (!currentFolder && !navigating.current) {
        // The user can set the preference while the saved location is resolving.
        pendingHidden.current = hidden.current = value;
        setRequestedHidden(value);
        localStorage.setItem(SHOW_HIDDEN_KEY, String(value));
      } else if (await load(currentFolder, "refresh", value)) {
        localStorage.setItem(SHOW_HIDDEN_KEY, String(value));
      }
    },
  };
}
