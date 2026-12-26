// Run with Electron after npm run build. Use a disposable settings directory.
import { app } from "electron";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const profile = fs.mkdtempSync(path.join(os.tmpdir(), "amba-perf-"));
app.setPath("userData", profile);
app.setPath("appData", profile);
app.on("quit", () => fs.rmSync(profile, { recursive: true, force: true }));
app.once("browser-window-created", (_, win) => {
  win.webContents.once("did-finish-load", async () => {
    try {
      const timing = await win.webContents.executeJavaScript(`(async function() {
        const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
        const wait = async (test) => {
          while (!test()) {
            if (performance.now() > 90000) throw Error("Viewer timed out");
            await frame();
          }
          await frame();
          return Math.round(performance.now());
        };
        const cards = () => {
          const grid = document.querySelector(".folder-grid")?.getBoundingClientRect();
          return [...document.querySelectorAll(".thumb-card")].filter(card => {
            const rect = card.getBoundingClientRect();
            return rect.bottom > grid.top && rect.top < grid.bottom;
          });
        };
        const ready = c => c.querySelector("img")?.naturalWidth > 0;
        const first = await wait(() => cards().some(ready));
        const visible = await wait(() => cards().length && cards().every(ready));
        const count = cards().length;
        const start = performance.now();
        cards()[0].dispatchEvent(new MouseEvent("dblclick", {bubbles:true, button:0}));
        const shown = await wait(() => document.querySelector(".jpeg-viewer canvas") &&
          !document.querySelector(".viewer-toolbar button:nth-child(3)")?.disabled);
        return { firstThumbMs: first, visibleMs: visible, count, viewerFrameMs: Math.round(shown - start) };
      })()`);
      console.log("Viewer timing", JSON.stringify(timing));
    } catch (e) {
      console.error(e);
      process.exitCode = 1;
    } finally { app.quit(); }
  });
});
await import("../dist-electron/main.js");
