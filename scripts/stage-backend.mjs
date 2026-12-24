import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const binaryName = process.platform === "win32" ? "amba-backend.exe" : "amba-backend";
const source =
  process.env.AMBA_BACKEND_BIN || path.join(root, "backend", "target", "release", binaryName);
const destinationDir = path.join(root, "build", "backend");
const destination = path.join(destinationDir, binaryName);

if (!fs.existsSync(source)) {
  throw new Error(`Release backend binary was not found at ${source}`);
}

fs.mkdirSync(destinationDir, { recursive: true });
fs.copyFileSync(source, destination);
if (process.platform !== "win32") {
  fs.chmodSync(destination, 0o755);
}
