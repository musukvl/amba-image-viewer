import { describe, expect, it } from "vitest";
import { parentPath } from "./format";

describe("parentPath", () => {
  it("returns the drive root for a file stored at the drive root", () => {
    expect(parentPath("C:\\photo.jpg")).toBe("C:\\");
    expect(parentPath("C:/photo.jpg")).toBe("C:\\");
    expect(parentPath("C:")).toBe("C:\\");
  });

  it("keeps Unix parents and the filesystem root", () => {
    expect(parentPath("/home/musuk/photo.jpg")).toBe("/home/musuk");
    expect(parentPath("/photo.jpg")).toBe("/");
  });

  it("finds the parent of a non-UTF-8 encoded path", () => {
    const encoded = `amba-bytes:${Buffer.from("/tmp/amba-nonutf8-open/p\u00ff.jpg", "binary").toString("hex")}`;
    expect(parentPath(encoded)).toBe("/tmp/amba-nonutf8-open");
  });

  it("walks SMB URLs up to the network device", () => {
    expect(parentPath("smb://musukbox.local/photo/raw/2025-08-17")).toBe(
      "smb://musukbox.local/photo/raw",
    );
    expect(parentPath("smb://musukbox.local/photo")).toBe("smb://musukbox.local");
    expect(parentPath("smb://musukbox.local")).toBe("smb://musukbox.local");
  });
});
