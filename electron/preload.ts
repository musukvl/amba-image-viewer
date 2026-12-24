import { contextBridge, ipcRenderer } from "electron";

contextBridge.exposeInMainWorld("amba", {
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
