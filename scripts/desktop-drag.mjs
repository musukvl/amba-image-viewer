// Run only on a disposable desktop. This test moves the system pointer.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import { files, imageNames, launchViewer, verifyFiles, writeFiles } from "./desktop-test.mjs";
import koffi from "koffi";

const mac = process.platform === "darwin";
const windows = process.platform === "win32";
const handoff = process.argv.includes("--handoff");
// Windows TEMP is usually below hidden AppData, which the tree omits by default.
const parent = windows ? os.homedir() : fs.realpathSync(os.tmpdir());
const root = fs.mkdtempSync(path.join(parent, "amba-drag-"));
const source = path.join(root, "Photos"), target = path.join(root, "Drop here");
const run = (cmd, ...args) => execFileSync(cmd, args.map(String), { encoding: "utf8", timeout: 30000 }).trim();
const xdo = (...args) => run("xdotool", ...args);

function openTarget(right, top) {
  const x = right - 710, y = top + 20;
  if (mac) {
    const id = run("osascript", "-e", `
      on run argv
        set dest to (POSIX file (item 1 of argv)) as alias
        tell application "Finder"
          activate
          set win to make new Finder window to dest
          set bounds of win to {${x}, ${y}, ${right - 10}, ${y + 500}}
          set current view of win to icon view
          return id of win
        end tell
      end run`, target);
    return () => run("osascript", "-e", 'tell application "Finder" to close Finder window id ' + Number(id));
  }
  if (windows) {
    const shell = script => execFileSync("powershell.exe", ["-NoProfile", "-STA", "-Command", `
      $ErrorActionPreference = 'Stop'
      $shell = New-Object -ComObject Shell.Application
      function Get-TestWindow {
        $shell.Windows() | Where-Object { $_.Document.Folder.Self.Path -eq $env:AMBA_DROP_TARGET } | Select-Object -First 1
      }
      ${script}`], { timeout: 25000, env: { ...process.env, AMBA_DROP_TARGET: target } });
    shell(`
      $shell.Open($env:AMBA_DROP_TARGET)
      for ($i=0; $i -lt 50; $i++) {
        Start-Sleep -Milliseconds 200
        $win = Get-TestWindow
        if ($win) { break }
      }
      if (!$win) { throw 'Explorer did not open the target folder' }
      $win.Left = ${x}
      $win.Top = ${y}
      $win.Width = 700
      $win.Height = 500`);
    return () => shell('$win = Get-TestWindow; if ($win) { $win.Quit() }');
  }
  const manager = spawn("nautilus", ["-w", target], { stdio: "ignore" });
  manager.unref();
  const id = xdo("search", "--sync", "--onlyvisible", "--name", "^Drop here$").split("\n")[0];
  xdo("windowmove", id, x, y, "windowsize", id, 700, 500);
  return () => xdo("windowclose", id);
}

function pointer() {
  if (mac) {
    const cg = koffi.load("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics");
    const point = koffi.struct("CGPoint", { x: "double", y: "double" });
    const create = cg.func("CGEventCreateMouseEvent", "void *", ["void *", "int", point, "int"]);
    const post = cg.func("void CGEventPost(int, void *)");
    const release = koffi.load("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation").func("void CFRelease(void *)");
    return (kind, x, y) => {
      const event = create(null, { move: 5, down: 1, drag: 6, up: 2 }[kind], { x, y }, 0);
      post(0, event);
      release(event);
    };
  }
  if (windows) {
    const user = koffi.load("user32.dll");
    const move = user.func("int __stdcall SetCursorPos(int, int)");
    const button = user.func("void __stdcall mouse_event(uint32_t, uint32_t, uint32_t, uint32_t, uintptr_t)");
    return (kind, x, y) => {
      assert(move(x, y), "Windows needs an interactive desktop");
      if (kind === "down" || kind === "up") button(kind === "down" ? 2 : 4, 0, 0, 0, 0);
    };
  }
  return (kind, x, y) => kind === "down" || kind === "up" ? xdo("mouse" + kind, 1) : xdo("mousemove", x, y);
}

let app, closeTarget;
try {
  fs.mkdirSync(source);
  fs.mkdirSync(target);
  writeFiles(source);
  app = await launchViewer(root, source);
  const page = await app.firstWindow();
  page.on("pageerror", error => console.error(error.message));
  page.setDefaultTimeout(15000);
  const area = await app.evaluate(({ screen, BrowserWindow }) => {
    const area = screen.getPrimaryDisplay().workArea;
    BrowserWindow.getAllWindows()[0].setBounds({ x: area.x, y: area.y, width: 865, height: 610 });
    return area;
  });
  const right = area.x + area.width;
  if (!handoff) {
    assert(area.width >= 1000, "Drag test needs at least 1000 screen points");
    closeTarget = openTarget(right, area.y);
    // On Linux xdotool already waited for a visible Nautilus window.
    if (mac || windows) await wait(800);
  }
  const origin = await app.evaluate(({ app, BrowserWindow }) => {
    const win = BrowserWindow.getAllWindows()[0];
    app.focus({ steal: true });
    win.moveTop();
    win.focus();
    return win.getContentBounds();
  });
  await page.getByRole("button", { name: "Folders", exact: true }).click();
  const row = name => page.locator('.tree-label[title="' + name + '"]');
  for (const name of imageNames) await row(name).click({ modifiers: [mac ? "Meta" : "Control"] });
  await page.waitForFunction(() => document.querySelectorAll(".tree-item.selected").length === 2);
  const box = await row(imageNames[0]).boundingBox();
  if (handoff) {
    // A Windows service session has no Explorer desktop. Exercise a trusted
    // Chromium drag and check the exact files handed to the native API.
    await app.evaluate(({ BrowserWindow }) => {
      globalThis.draggedFiles = new Promise(resolve => {
        const timer = setTimeout(() => resolve(null), 5000);
        BrowserWindow.getAllWindows()[0].webContents.startDrag = ({ files, icon }) => {
          clearTimeout(timer);
          resolve(icon.isEmpty() ? [] : files);
        };
      });
    });
    await page.mouse.move(box.x + 25, box.y + box.height / 2);
    await page.mouse.down();
    try {
      await page.mouse.move(box.x + 60, box.y + box.height / 2, { steps: 5 });
      const dragged = await app.evaluate(() => globalThis.draggedFiles);
      assert(dragged, "Electron did not receive startDrag");
      assert.deepEqual(dragged.sort(), files(source).sort());
    } finally {
      await page.mouse.up();
    }
    console.log("PASS file tree selection handed to Electron startDrag");
  } else {
    const sx = origin.x + Math.round(box.x + 25), sy = origin.y + Math.round(box.y + box.height / 2);
    const tx = right - 95, ty = area.y + 315;
    console.log("Dragging from", sx, sy, "to", tx, ty, "in", area);
    const mouse = pointer();
    mouse("move", sx, sy);
    await wait(100);
    mouse("down", sx, sy);
    try {
      await wait(120);
      mouse("drag", sx + 15, sy);
      await wait(400);
      for (let i = 1; i <= 40; ++i) {
        mouse("drag", Math.round(sx + (tx - sx) * i / 40), Math.round(sy + (ty - sy) * i / 40));
        await wait(25);
      }
      await wait(400);
    } finally {
      mouse("up", tx, ty);
    }
    await verifyFiles(target);
    await verifyFiles(source);
    console.log("PASS native file tree drag to", mac ? "Finder" : windows ? "Explorer" : "Nautilus");
  }
} finally {
  try {
    closeTarget?.();
  } finally {
    await app?.close();
    fs.rmSync(root, { recursive: true, force: true, maxRetries: 3 });
  }
}
