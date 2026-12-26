import { createRequire } from "node:module";

const GW_OWNER = 4;
const GW_ENABLEDPOPUP = 6;

type WindowApi = {
  allow(pid: number): number;
  foreground(): number | bigint;
  window(handle: bigint, type: number): number | bigint;
  visible(handle: bigint): number;
  activate(handle: bigint): number;
};

function loadUser32(): WindowApi {
  const koffi: typeof import("koffi") = createRequire(import.meta.url)("koffi");
  const user32 = koffi.load("user32.dll");
  return {
    allow: user32.func("int __stdcall AllowSetForegroundWindow(uint32_t)"),
    foreground: user32.func("uintptr_t __stdcall GetForegroundWindow()"),
    window: user32.func("uintptr_t __stdcall GetWindow(uintptr_t, uint32_t)"),
    visible: user32.func("int __stdcall IsWindowVisible(uintptr_t)"),
    activate: user32.func("int __stdcall SetForegroundWindow(uintptr_t)"),
  };
}

let native: WindowApi | undefined;

function getUser32() {
  return native ??= loadUser32();
}

// Only the foreground process can delegate activation. Grant it immediately
// before sending the request, and only to our own child process.
export async function showWindowsChooser(
  handle: Buffer,
  pid: number | undefined,
  invoke: (owner: string) => Promise<unknown>,
  load: () => WindowApi = getUser32,
) {
  const owner = handle.length === 8 ? handle.readBigUInt64LE() : BigInt(handle.readUInt32LE());
  let timer: ReturnType<typeof setInterval> | undefined;
  try {
    const api = load();
    if (pid && BigInt(api.foreground()) === owner) {
      if (!api.allow(pid)) console.warn("Windows declined foreground permission for Open with");
      // Some shell versions display the modal popup without activating it.
      // Stop as soon as focus leaves the viewer, including a user switching apps.
      let attempts = 40;
      timer = setInterval(() => {
        if (BigInt(api.foreground()) !== owner || --attempts === 0) {
          clearInterval(timer);
          return;
        }
        const popup = BigInt(api.window(owner, GW_ENABLEDPOPUP));
        if (popup && popup !== owner && api.visible(popup) && BigInt(api.window(popup, GW_OWNER)) === owner) {
          clearInterval(timer);
          api.activate(popup);
        }
      }, 50);
    }
  } catch (error) {
    // Keep the normal shell chooser available if native activation is unavailable.
    console.warn("Could not grant foreground permission to Open with", error);
  }
  try {
    return await invoke(owner.toString());
  } finally {
    clearInterval(timer);
  }
}
