import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { files, launchViewer, verifyFiles, writeFiles } from "./desktop-test.mjs";

if (process.platform !== "darwin") throw new Error("This test requires a macOS desktop session.");
const useFinder = process.argv.includes("--finder");
const root = fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()), "amba-clipboard-"));
const source = path.join(root, "Originals");
const exchange = path.join(root, "Finder");
const destination = path.join(root, "Imported");
const tool = path.join(root, "pasteboard");
const board = (action, paths) => execFileSync(tool, [action, ...paths], { timeout: 15000 });
let windowID = "";
const finder = action => execFileSync("/usr/bin/osascript",
  ["scripts/finder-clipboard.applescript", action, exchange, windowID],
  { encoding: "utf8", timeout: 60000 }).trim();

let app, writer, written;
function publish(paths) {
  written = paths;
  writer = spawn(tool, ["write", ...paths], { stdio: "inherit" });
}
try {
  for (const dir of [source, exchange, destination]) fs.mkdirSync(dir);
  writeFiles(source);
  execFileSync("xcrun", ["swiftc", "scripts/mac-pasteboard.swift", "-o", tool], { timeout: 120000 });

  app = await launchViewer(root, source, process.env.AMBA_GUI_EXECUTABLE);
  const page = await app.firstWindow();
  page.setDefaultTimeout(15000);
  await page.waitForFunction(() => document.querySelectorAll(".thumb-card").length === 2);
  await page.locator(".thumb-card").first().click();
  await page.keyboard.press("Meta+a");
  await page.keyboard.press("Meta+c");
  board("check", files(source));
  console.log("PASS Amba Command-C publishes three native file URLs for two selected images");

  if (useFinder) {
    windowID = finder("open");
    finder("paste");
    await verifyFiles(exchange);
    console.log("PASS Finder Command-V pasted all three files from Amba");
    finder("copy");
  } else {
    writeFiles(exchange);
    publish(files(exchange));
  }
  board("check", files(exchange));
  await app.evaluate(({ app, BrowserWindow }) => {
    app.focus({ steal: true });
    BrowserWindow.getAllWindows()[0].focus();
  });
  const address = page.locator(".address-input");
  await address.fill(destination);
  await address.press("Enter");
  await page.waitForFunction(dir => document.querySelector(".info-pane")?.innerText.includes(dir), destination);
  // A stale local selection would produce identical bytes from Originals.
  // Verify Amba reads the exact paths Finder or AppKit supplied.
  const incoming = () => page.evaluate(() => window.amba.invoke("read_clipboard_files"));
  assert.deepEqual((await incoming()).sort(), files(exchange).sort());
  await page.keyboard.press("Meta+v");
  await page.getByText("Copied 3 items", { exact: true }).waitFor();
  await verifyFiles(destination);
  await verifyFiles(source);
  await verifyFiles(exchange);
  console.log("PASS " + (useFinder ? "Finder" : "AppKit") + " to Amba Command-V preserves all files and bytes");

  if (useFinder) {
    // Exercise the independent AppKit writer without a second build or launch.
    const jpeg = files(source).filter(file => file.endsWith(".jpg"));
    publish(jpeg);
    board("check", jpeg);
    assert.deepEqual(await incoming(), jpeg);
    console.log("PASS AppKit JPEG selection leaves the adjacent XMP out of the clipboard");
  }
} finally {
  try {
    if (windowID) finder("close");
    if (fs.existsSync(tool)) {
      if (written) board("clear", written);
      if (useFinder) board("clear", files(exchange));
      board("clear", files(source));
    }
  } finally {
    writer?.kill();
    await app?.close();
    fs.rmSync(root, { recursive: true, force: true });
  }
}
