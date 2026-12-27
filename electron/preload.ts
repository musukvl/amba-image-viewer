import { contextBridge, ipcRenderer } from "electron";
import os from "node:os";
import path from "node:path";

// These paths are available before the backend resolves a saved network folder.
const home = os.homedir();

contextBridge.exposeInMainWorld("amba", {
  home,
  root: path.parse(home).root,
  invoke(cmd: string, args?: Record<string, unknown>) {
    return ipcRenderer.invoke("amba:invoke", cmd, args ?? {});
  },
  on(eventName: string, handler: (payload: unknown) => void) {
    const listener = (_event: unknown, payload: unknown) => handler(payload);
    ipcRenderer.on(`amba:${eventName}`, listener);
    return () => {
      ipcRenderer.removeListener(`amba:${eventName}`, listener);
    };
  },
});
