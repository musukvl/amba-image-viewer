import { useState, useCallback, useEffect } from "react";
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
  const rootPaths = new Set(treeRoots.map((root) => root.path));
  const refreshStorage = useCallback(() => {
    void listStorage().then(setStorage).catch((err) => notify(errorMessage(err), true));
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

  useEffect(() => {
    if (ready && desktopAvailable()) {
      refreshStorage();
      void refreshNetwork();
    }
  }, [ready, refreshNetwork, refreshStorage]);

  function refreshTree() {
    // A folder refresh also reloads the expanded branches through treeRefreshKey.
    if (currentFolder) void refreshFolder(currentFolder);
    refreshStorage();
    void listRoots().then(setFilesystemRoots).catch((err) => notify(errorMessage(err), true));
    if (!networkLoading) void refreshNetwork();
  }


  return { treeRoots, rootPaths, setFilesystemRoots, refreshTree };
}
