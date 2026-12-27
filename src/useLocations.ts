import { oneDriveRoot } from "./storage";
import { locationKey } from "./format";
import { useState, useCallback, useEffect, useRef } from "react";
import { desktopAvailable, listNetwork, listStorage, listRoots, errorMessage } from "./backend";
import { fileTreeRoots } from "./session";
import type { StorageLocation } from "./types";

export function useLocations(ready: boolean, currentFolder: string, homeFolder: string,
  refreshFolder: (folder: string) => Promise<unknown>, notify: (message: string, error?: boolean) => void) {
  const [storage, setStorage] = useState<StorageLocation[]>([]);
  const [filesystemRoots, setFilesystemRoots] = useState<string[]>([]);
  const [networkRoots, setNetworkRoots] = useState<string[]>([]);
  const [networkLoading, setNetworkLoading] = useState(false);
  const treeRoots = fileTreeRoots(filesystemRoots, networkRoots, currentFolder, homeFolder, storage);
  const rootPaths = new Set(treeRoots.map((root) => locationKey(root.path)));
  const [discoveryRevision, refresh] = useState(0);
  const storageGeneration = useRef(0);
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
    try {
      // Show mounted servers while the operating system discovers the others.
      const mounted = await listNetwork(true);
      setNetworkRoots((previous) => previous.length ? previous : mounted);
      setNetworkRoots(await listNetwork());
    } catch (err) {
      notify(errorMessage(err), true);
    } finally {
      setNetworkLoading(false);
    }
  }, [notify]);

  // Opening a pasted URI may mount a new account during navigation.
  const cloudRoot = oneDriveRoot(currentFolder);
  useEffect(() => {
    if (ready && desktopAvailable()) refreshStorage();
  }, [ready, refreshStorage, cloudRoot]);

  useEffect(() => {
    if (ready && desktopAvailable()) {
      void refreshNetwork();
    }
  }, [ready, refreshNetwork]);

  function refreshTree() {
    // Refresh expanded branches even when the active device disconnected.
    refresh(n => n + 1);
    if (currentFolder) void refreshFolder(currentFolder);
    refreshStorage();
    void listRoots().then(setFilesystemRoots).catch((err) => notify(errorMessage(err), true));
    if (!networkLoading) void refreshNetwork();
  }


  return { treeRoots, rootPaths, networkLoading, discoveryRevision, setFilesystemRoots, refreshTree };
}
