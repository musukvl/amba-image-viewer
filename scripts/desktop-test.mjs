import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import electron from "electron";
import { _electron } from "playwright-core";

export function launchViewer(root, folder, packaged) {
  const env = { ...process.env, AMBA_CONFIG_DIR: path.join(root, "settings") };
  delete env.VITE_DEV_SERVER_URL;
  const args = packaged ? [] : [".", "--no-sandbox"];
  return _electron.launch({
    executablePath: packaged || electron,
    args: [...args, "--user-data-dir=" + path.join(root, "profile"), "--", folder],
    env,
    timeout: 15000,
  });
}

const fixtures = new Map([
  ["Second image.png", "formats/square.png"],
  ["Фото #1 %.jpg", "alpha.jpg"],
  ["Фото #1 %.xmp", "alpha.xmp"],
].map(([name, file]) => [name, fs.readFileSync(new URL("./fixtures/" + file, import.meta.url))]));

export const imageNames = [...fixtures.keys()].filter(name => !name.endsWith(".xmp"));
export const files = dir => [...fixtures.keys()].map(name => path.join(dir, name));

export function writeFiles(dir) {
  for (const [name, bytes] of fixtures) fs.writeFileSync(path.join(dir, name), bytes);
}

export async function verifyFiles(dir) {
  const deadline = Date.now() + 10000;
  for (const [name, bytes] of fixtures) {
    const file = path.join(dir, name);
    while (Date.now() < deadline && fs.statSync(file, { throwIfNoEntry: false })?.size !== bytes.length) {
      await wait(100);
    }
    assert(fs.readFileSync(file).equals(bytes), "Content changed in " + file);
  }
  assert.deepEqual(fs.readdirSync(dir).filter(name => name !== ".DS_Store").sort(), [...fixtures.keys()].sort());
}
