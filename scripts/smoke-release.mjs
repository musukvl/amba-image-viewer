import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { launchViewer } from "./desktop-test.mjs";

for (const file of ["dist/index.html", "dist-electron/main.js",
  process.platform === "win32" ? "backend/target/release/amba-backend.exe" : "backend/target/release/amba-backend"]) {
  assert(fs.existsSync(file), "Missing " + file + ". Run npm run build first.");
}

const root = fs.mkdtempSync(path.join(os.tmpdir(), "amba-smoke-"));
const folder = process.argv[2] || path.join(root, "photos");
let app;
try {
  fs.mkdirSync(folder, { recursive: true });
  const jpeg = path.join(folder, "smoke.jpg");
  if (!fs.existsSync(jpeg)) fs.copyFileSync(new URL("./fixtures/alpha.jpg", import.meta.url), jpeg);

  app = await launchViewer(root, folder);
  const page = await app.firstWindow({ timeout: 15000 });
  page.setDefaultTimeout(15000);
  await page.locator('.thumb-card img[alt="smoke.jpg"]').dblclick();
  await page.locator(".viewer-zoom").waitFor();
  assert.equal(await page.locator(".viewer-filename").textContent(), "smoke.jpg");
  console.log("Release smoke test passed");
} finally {
  await app?.close();
  fs.rmSync(root, { recursive: true, force: true, maxRetries: 3 });
}
