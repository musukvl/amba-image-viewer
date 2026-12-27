import { describe, expect, it } from "vitest";
import { formatAddress, formatPath, isFolderAncestor, parentPath, rebasePath } from "./format";
import { fileName } from "./transfer";

describe("SMB path display", () => {
  it("shows UTF-8 folder and file names without URL escapes", () => {
    const path = "smb://musukbox/photo/%D0%93%D0%B0%D0%BB%D0%B5%D1%80%D0%B5%D1%8F%20%D0%BA%D0%B0%D0%BC%D0%B5%D1%80%D1%8B%20SkyDrive";
    const readable = "smb://musukbox/photo/Галерея камеры SkyDrive";
    expect(formatAddress(path)).toBe(readable);
    expect(formatAddress(readable)).toBe(readable);
    expect(formatPath(path + "/A%2BB%20%231.jpg")).toBe(readable + "/A+B #1.jpg");
    expect(formatPath("SMB://nas/My%20Share/東京/%F0%9F%93%B7")).toBe("SMB://nas/My Share/東京/📷");
  });

  it("decodes once and keeps literal escapes and trailing spaces editable", () => {
    const path = "smb://nas/photo/100%25%20done/literal%2520%20";
    expect(formatPath(path)).toBe("smb://nas/photo/100% done/literal%20 ");
    expect(fileName(path)).toBe("literal%20 ");
    expect(formatAddress(path)).toBe("smb://nas/photo/100% done/literal%2520%20");
  });

  it("keeps malformed and unsafe components intact", () => {
    const path = "smb://nas/Photos%20here/%FE/%2F/%5C/line%0Abreak/100%";
    expect(formatAddress(path)).toBe("smb://nas/Photos here/%FE/%2F/%5C/line%0Abreak/100%");
  });

  it.each(["C:\\My%20Photos", "/home/%20", "\\\\nas\\My%20Share", "device://id/a%20b"])(
    "leaves other paths unchanged: %s", path => {
      expect(formatPath(path)).toBe(path);
      expect(formatAddress(path)).toBe(path);
    },
  );
});

describe("rebasePath", () => {
  it.each([
    ["C:\\Photos", "C:\\Album", "\\Day 1"],
    ["/home/me/Photos", "/home/me/Album", "/Day 1"],
    ["smb://nas/photo/A", "smb://nas/photo/B%20C", "/Day%201"],
  ])("moves the active folder and its descendants under %s", (from, to, suffix) => {
    expect(rebasePath(from, from, to)).toBe(to);
    expect(rebasePath(from + suffix, from, to)).toBe(to + suffix);
    expect(rebasePath(from + "2", from, to)).toBe(from + "2");
    expect(isFolderAncestor(from, from + suffix)).toBe(true);
    expect(isFolderAncestor(from, from + "2")).toBe(false);
  });
});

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

it("preserves OneDrive accounts and decodes each folder component only once", () => {
  const root = "onedrive://user+photos@example.com";
  const uri = root + "/OneDrive/%D0%AF%20%D1%82%D1%83%D1%82/%2520";
  expect(formatAddress(uri)).toBe(root + "/OneDrive/Я тут/%2520");
  expect(formatPath(uri)).toBe(root + "/OneDrive/Я тут/%20");
  expect(parentPath(root + "/OneDrive")).toBe(root);
  expect(parentPath(root)).toBe(root);
});
