// The sandboxed preload can require Electron, but has no Node filesystem access.
import { contextBridge, ipcRenderer, webUtils } from "electron";

// A native drag loses Amba's custom HTML data. Accept a drop back into this
// window only for the exact physical files that left it in this gesture.
function fileDragBridge() {
  let gesture: DragEvent | null = null;
  let active: { files: string[]; sources: string[] } | null = null;
  let drop: DragEvent | null = null;
  function reset() {
    gesture = active = drop = null;
  }
  for (const name of ["mousedown", "mouseup", "blur", "dragend"]) window.addEventListener(name, reset);
  window.addEventListener("keydown", event => { if (event.key === "Escape") reset(); });
  window.addEventListener("dragstart", event => {
    reset();
    if (event.isTrusted) gesture = event;
  }, true);
  window.addEventListener("drop", event => {
    if (event.isTrusted) drop = event;
  }, true);
  return {
    async startFileDrag(sources: string[]) {
      const start = gesture;
      if (!start?.eventPhase) return;
      const prepared = await ipcRenderer.invoke("amba:invoke", "prepare_file_drag", { paths: sources });
      if (!prepared || start !== gesture) return;
      active = { files: prepared.files, sources };
      await ipcRenderer.invoke("amba:invoke", "start_file_drag", { id: prepared.id });
    },
    takeFileDrop() {
      if (!active || !drop?.eventPhase || !drop.dataTransfer) return null;
      const { files, sources } = active;
      const received = Array.from(drop.dataTransfer.files, file => webUtils.getPathForFile(file));
      reset();
      const expected = new Set(files);
      return received.length === files.length && received.every(path => expected.delete(path)) ? sources : null;
    },
  };
}

const argument = process.argv.find(arg => arg.startsWith("--amba-bootstrap="));
if (process.isMainFrame && argument) {
  const { entry, home, root, commands, events } = JSON.parse(decodeURIComponent(argument.split("=")[1]));
  if (location.href.split(/[?#]/, 1)[0] === entry) {
    contextBridge.exposeInMainWorld("amba", {
      home, root,
      ...(commands.includes("start_file_drag") ? fileDragBridge() : {}),
      invoke(cmd: string, args?: Record<string, unknown>) {
        if (!commands.includes(cmd) || cmd === "prepare_file_drag" || cmd === "start_file_drag") {
          return Promise.reject(new Error("Command unavailable in this window"));
        }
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
