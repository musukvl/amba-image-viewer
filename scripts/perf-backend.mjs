import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const folder = process.argv[2] || "/home/musuk/Pictures/2026-12-13-lennusadam";
const binary = path.join(root, "backend", "target", "release", "amba-backend");

function nowMs() {
  return Number(process.hrtime.bigint()) / 1e6;
}

class BackendClient {
  constructor(child) {
    this.child = child;
    this.nextId = 1;
    this.pending = new Map();
    this.buffer = "";
    child.stdout.setEncoding("utf8");
    child.stdout.on("data", (chunk) => this.onData(chunk));
  }

  onData(chunk) {
    this.buffer += chunk;
    let newline = this.buffer.indexOf("\n");
    while (newline >= 0) {
      const line = this.buffer.slice(0, newline).trim();
      this.buffer = this.buffer.slice(newline + 1);
      if (line) {
        const message = JSON.parse(line);
        if (typeof message.id === "number" && this.pending.has(message.id)) {
          const pending = this.pending.get(message.id);
          this.pending.delete(message.id);
          if (message.ok) {
            pending.resolve(message.result);
          } else {
            pending.reject(new Error(message.error || "backend failed"));
          }
        }
      }
      newline = this.buffer.indexOf("\n");
    }
  }

  invoke(cmd, args = {}) {
    const id = this.nextId++;
    this.child.stdin.write(`${JSON.stringify({ id, cmd, args })}\n`);
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
    });
  }
}

async function time(label, work) {
  const started = nowMs();
  const result = await work();
  return { label, ms: nowMs() - started, result };
}

if (!fs.existsSync(binary)) {
  throw new Error(`Release backend missing: ${binary}`);
}
if (!fs.existsSync(folder)) {
  throw new Error(`Folder missing: ${folder}`);
}

const child = spawn(binary, [], { stdio: ["pipe", "pipe", "inherit"] });
const client = new BackendClient(child);

try {
  await client.invoke("load_startup_state");
  const listed = await time("list", () =>
    client.invoke("open_folder", { path: folder, showHidden: false }),
  );
  const jpegs = listed.result.entries.filter((entry) => entry.isJpeg);

  const metadata = await time("metadata_all", async () => {
    for (const jpeg of jpegs) {
      await client.invoke("read_metadata", { path: jpeg.path });
    }
  });

  const geo = await time("geo_scan", () =>
    client.invoke("folder_geo_points", { path: folder, showHidden: false }),
  );

  const thumbsFirst = await time("thumb_first", async () => {
    const sources = {};
    for (const jpeg of jpegs) {
      const thumb = await client.invoke("load_thumbnail", { path: jpeg.path });
      sources[thumb.source] = (sources[thumb.source] || 0) + 1;
    }
    return sources;
  });

  const thumbsSecond = await time("thumb_second", async () => {
    for (const jpeg of jpegs) {
      await client.invoke("load_thumbnail", { path: jpeg.path });
    }
  });

  const opened = await time("open_sample", () =>
    client.invoke("read_image_data_url", { path: jpegs[0].path }),
  );

  console.log(
    JSON.stringify(
      {
        folder,
        entries: listed.result.itemCount,
        jpegs: jpegs.length,
        list_ms: Number(listed.ms.toFixed(1)),
        metadata_all_ms: Number(metadata.ms.toFixed(1)),
        geo_scan_ms: Number(geo.ms.toFixed(1)),
        geo_points: geo.result.length,
        thumb_first_ms: Number(thumbsFirst.ms.toFixed(1)),
        thumb_sources: thumbsFirst.result,
        thumb_second_ms: Number(thumbsSecond.ms.toFixed(1)),
        open_sample_ms: Number(opened.ms.toFixed(1)),
        open_sample_chars: opened.result.length,
        sample_jpeg: jpegs[0].name,
      },
      null,
      2,
    ),
  );
} finally {
  child.kill();
}
