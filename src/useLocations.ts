import { oneDriveRoot } from "./storage";
import { locationKey } from "./format";
import { useState, useCallback, useEffect, useRef } from "react";
import { desktopAvailable, listNetwork, listStorage, listRoots, errorMessage } from "./backend";
import { fileTreeRoots } from "./session";
import type { StorageLocation } from "./types";

export function useLocations(currentFolder: string, homeFolder: string,
  refreshFolder: (folder: string) => Promise<unknown>, notify: (message: string, error?: boolean) => void) {
  const [storage, setStorage] = useState<StorageLocation[]>([]);
  const [filesystemRoots, setFilesystemRoots] = useState(() => window.amba?.root ? [window.amba.root] : []);
  const [networkRoots, setNetworkRoots] = useState<string[]>([]);
  const [networkLoading, setNetworkLoading] = useState(desktopAvailable);
  const [networkError, setNetworkError] = useState("");
  const [discover, setDiscover] = useState(false);
  const treeRoots = fileTreeRoots(filesystemRoots, networkRoots, currentFolder, homeFolder, storage);
  const rootPaths = new Set(treeRoots.map((root) => locationKey(root.path)));
  const [discoveryRevision, refresh] = useState(0);
  const storageGeneration = useRef(0);
  const refreshRoots = useCallback(() => {
    void listRoots().then(setFilesystemRoots).catch(err => notify(errorMessage(err), true));
  }, [notify]);
  const refreshStorage = useCallback(() => {
    const id = ++storageGeneration.current;
    void listStorage().then(next => {
      if (id === storageGeneration.current) setStorage(next);
    }).catch(err => {
      if (id === storageGeneration.current) notify(errorMessage(err), true);
    });
  }, [notify]);

  const refreshNetwork = useCallback(async () => {
    setNetworkLoading(true);
    setNetworkError("");
    try {
      // Show mounted servers while the operating system discovers the others.
      const mounted = await listNetwork(true);
      setNetworkRoots((previous) => previous.length ? previous : mounted);
      setNetworkRoots(await listNetwork());
    } catch (err) {
      setNetworkError(errorMessage(err));
    } finally {
      setNetworkLoading(false);
    }
  }, []);

  // Paint Home and the local drive before starting device and network discovery.
  useEffect(() => {
    if (!desktopAvailable()) return;
    const frame = requestAnimationFrame(() => setDiscover(true));
    return () => cancelAnimationFrame(frame);
  }, []);

  useEffect(() => {
    if (!discover) return;
    refreshRoots();
    void refreshNetwork();
  }, [discover, refreshRoots, refreshNetwork]);

  // Opening a pasted URI may mount a new account during navigation.
  const cloudRoot = oneDriveRoot(currentFolder);
  useEffect(() => {
    if (discover) refreshStorage();
  }, [discover, refreshStorage, cloudRoot]);

  function refreshTree() {
    // Refresh expanded branches even when the active device disconnected.
    refresh(n => n + 1);
    if (currentFolder) void refreshFolder(currentFolder);
    refreshStorage();
    refreshRoots();
    if (!networkLoading) void refreshNetwork();
  }


  const networkStatus = networkError || (networkLoading && !networkRoots.length ? "Searching for computers…" : "");
  return { treeRoots, rootPaths, networkStatus, discoveryRevision, refreshTree };
}
