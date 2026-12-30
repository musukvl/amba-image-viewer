import { describe, expect, it } from "vitest";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { parseLaunch } from "../electron/launch.ts";

describe("desktop command line", () => {
  it("renders a named export with optional explicit replacement", () => {
    const file = "photos/Õhtu #1.detail.print.AMBA";
    expect(parseLaunch(["electron", ".", "--", file], true)).toMatchObject({
      launchPath: path.resolve(file), render: true, force: false,
    });
    expect(parseLaunch(["Amba", "--force", pathToFileURL(file).href], false))
      .toMatchObject({ render: true, force: true });
    expect(parseLaunch(["Amba", "photo.amba.jpg"], false).render).toBe(false);
  });

  it("skips Electron's app argument and flags without restoring a bogus folder", () => {
    expect(parseLaunch(["electron", ".", "--no-sandbox"], true).launchPath).toBeUndefined();
    expect(parseLaunch(["electron", "--inspect=0", ".", "--", "a.PnG"], true).launchPath)
      .toBe(path.resolve("a.PnG"));
    expect(parseLaunch(["Amba.exe", "--updated"], false).launchPath).toBeUndefined();
  });

  it("prints the app version in packaged and development builds", () => {
    expect(parseLaunch(["Amba.exe", "--version"], false).version).toBe(true);
    expect(parseLaunch(["electron", ".", "--no-sandbox", "--version"], true).version).toBe(true);
  });

  it("uses the caller's working directory and preserves special characters", () => {
    const file = "folder with spaces/Õhtu #1%.jpg";
    expect(parseLaunch(["electron", ".", "--no-sandbox", file], true).launchPath).toBe(path.resolve(file));
    expect(parseLaunch(["Amba", pathToFileURL(file).href], false).launchPath).toBe(path.resolve(file));
    expect(parseLaunch(["Amba", "--", "--version"], false).launchPath).toBe(path.resolve("--version"));
    expect(parseLaunch(["Amba", "."], false).launchPath).toBe(process.cwd());
    expect(parseLaunch(["Amba", "smb://nas/photo"], false).launchPath).toBe("smb://nas/photo");
  });
});

it("passes OneDrive URIs from Files to GNOME without resolving them as relative paths", () => {
  const uri = "onedrive://user@example.com/OneDrive/%D0%AF%20here/1.jpg";
  expect(parseLaunch(["Amba", uri], false).launchPath).toBe(uri);
  expect(parseLaunch(["electron", ".", "--", uri], true).launchPath).toBe(uri);
});
