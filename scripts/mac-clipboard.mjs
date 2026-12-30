import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import electron from "electron";
import { _electron } from "playwright-core";

if (process.platform !== "darwin") throw new Error("This test requires a macOS desktop session.");
const useFinder = process.argv.includes("--finder");
const root = fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()), "amba-clipboard-"));
const source = path.join(root, "Originals");
const exchange = path.join(root, "Finder");
const destination = path.join(root, "Imported");
const tool = path.join(root, "pasteboard");
const fixtures = new Map([
  ["Фото #1 %.jpg", "alpha.jpg"],
  ["Фото #1 %.xmp", "alpha.xmp"],
  ["Second image.png", "formats/square.png"],
].map(([name, file]) => [name, fs.readFileSync(new URL("./fixtures/" + file, import.meta.url))]));
const files = dir => [...fixtures.keys()].map(name => path.join(dir, name));
const board = (action, dir) => execFileSync(tool, [action, ...files(dir)], { timeout: 15000 });
let windowID = "";
const finder = action => execFileSync("/usr/bin/osascript",
  ["scripts/finder-clipboard.applescript", action, exchange, windowID],
  { encoding: "utf8", timeout: 60000 }).trim();

async function verifyFiles(dir) {
  const deadline = Date.now() + 10000;
  while (files(dir).some(file => !fs.existsSync(file) ||
    fs.statSync(file).size !== fixtures.get(path.basename(file)).length) && Date.now() < deadline) {
    await wait(100);
  }
  assert.deepEqual(fs.readdirSync(dir).filter(name => name !== ".DS_Store").sort(), [...fixtures.keys()].sort());
  for (const [name, bytes] of fixtures) {
    assert(fs.readFileSync(path.join(dir, name)).equals(bytes), "Content changed in " + name);
  }
}

let app, writer;
try {
  for (const dir of [source, exchange, destination]) fs.mkdirSync(dir);
  for (const [name, bytes] of fixtures) fs.writeFileSync(path.join(source, name), bytes);
  execFileSync("xcrun", ["swiftc", "scripts/mac-pasteboard.swift", "-o", tool], { timeout: 120000 });

  const env = { ...process.env, AMBA_CONFIG_DIR: path.join(root, "settings") };
  delete env.VITE_DEV_SERVER_URL;
  const packaged = env.AMBA_GUI_EXECUTABLE;
  app = await _electron.launch({
    executablePath: packaged || electron,
    args: [...(packaged ? [] : ["."]), "--user-data-dir=" + path.join(root, "profile"), "--", source],
    env,
  });
  const page = await app.firstWindow();
  page.setDefaultTimeout(15000);
  await page.waitForFunction(() => document.querySelectorAll(".thumb-card").length === 2);
  await page.locator(".thumb-card").first().click();
  await page.keyboard.press("Meta+a");
  await page.keyboard.press("Meta+c");
  board("check", source);
  console.log("PASS Amba Command-C publishes three native file URLs for two selected images");

  if (useFinder) {
    windowID = finder("open");
    finder("paste");
    await verifyFiles(exchange);
    console.log("PASS Finder Command-V pasted all three files from Amba");
    finder("copy");
  } else {
    for (const [name, bytes] of fixtures) fs.writeFileSync(path.join(exchange, name), bytes);
    writer = spawn(tool, ["write", ...files(exchange)], { stdio: "inherit" });
  }
  board("check", exchange);
  await app.evaluate(({ app, BrowserWindow }) => {
    app.focus({ steal: true });
    BrowserWindow.getAllWindows()[0].focus();
  });
  const address = page.locator(".address-input");
  await address.fill(destination);
  await address.press("Enter");
  await page.waitForFunction(dir => document.querySelector(".info-pane")?.innerText.includes(dir), destination);
  // A stale local selection would produce identical bytes from Originals.
  // Verify Amba reads the new paths and groups the XMP with its JPEG.
  const incoming = await page.evaluate(() => window.amba.invoke("read_clipboard_files"));
  assert.deepEqual(incoming.sort(), files(exchange).filter(file => !file.endsWith(".xmp")).sort());
  await page.keyboard.press("Meta+v");
  await page.getByText("Copied 3 items", { exact: true }).waitFor();
  await verifyFiles(destination);
  await verifyFiles(source);
  await verifyFiles(exchange);
  console.log("PASS " + (useFinder ? "Finder" : "AppKit") + " to Amba Command-V preserves all files and bytes");
} finally {
  try {
    if (windowID) finder("close");
    if (fs.existsSync(tool)) {
      board("clear", exchange);
      board("clear", source);
    }
  } finally {
    writer?.kill();
    await app?.close();
    fs.rmSync(root, { recursive: true, force: true });
  }
}
