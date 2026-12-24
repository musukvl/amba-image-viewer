import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test, expect } from "vitest";
import { shellSettings } from "../electron/settings";

test("Electron restores legacy settings, clamps widths and serializes overlapping saves", async () => {
  const dir = await mkdtemp(join(tmpdir(), "amba-settings-"));
  try {
    const file = join(dir, "ui-state.json");
    const settings = shellSettings(dir, dir);
    expect((await settings.load()).lastFolder).toBeNull();
    const lastFolder = "smb://server/photo";
    await writeFile(
      file,
      JSON.stringify({ lastFolder, paneSizes: { fileTreeWidth: 5, infoPanelWidth: 3000 } }),
    );
    expect(await settings.load()).toEqual({
      lastFolder,
      paneSizes: { fileTreeWidth: 140, infoPanelWidth: 720 },
    });
    await Promise.all([
      settings.save({ lastFolder: "/old" }),
      settings.save({ lastFolder: "amba-bytes:ff" }),
    ]);
    expect(JSON.parse(await readFile(file, "utf8")).lastFolder).toBe("amba-bytes:ff");
    await writeFile(file, "invalid");
    expect(await settings.load()).toEqual({
      lastFolder: null,
      paneSizes: { fileTreeWidth: 240, infoPanelWidth: 300 },
    });
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});
