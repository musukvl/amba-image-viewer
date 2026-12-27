// The sandboxed preload can require Electron, but has no Node filesystem access.
import { contextBridge, ipcRenderer } from "electron";

const argument = process.argv.find(arg => arg.startsWith("--amba-bootstrap="));
if (process.isMainFrame && argument) {
  const { entry, home, root, commands, events } = JSON.parse(decodeURIComponent(argument.split("=")[1]));
  if (location.href.split(/[?#]/, 1)[0] === entry) {
    contextBridge.exposeInMainWorld("amba", {
      home, root,
      invoke(cmd: string, args?: Record<string, unknown>) {
        if (!commands.includes(cmd)) return Promise.reject(new Error("Command unavailable in this window"));
        return ipcRenderer.invoke("amba:invoke", cmd, args ?? {});
      },
      on(eventName: string, handler: (payload: unknown) => void) {
        if (!events.includes(eventName)) throw new Error("Event unavailable in this window");
        const listener = (_event: unknown, payload: unknown) => handler(payload);
        ipcRenderer.on(`amba:${eventName}`, listener);
        return () => ipcRenderer.removeListener(`amba:${eventName}`, listener);
      },
    });
  }
}
