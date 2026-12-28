import { expect, it } from "vitest";
import { fileManagerLabel } from "./components/ContextMenu";
import { canOpenInFileManager } from "./storage";

it.each([
  ["Win32", "Open in Explorer"],
  ["MacIntel", "Open in Finder"],
  ["Linux x86_64", "Open in File Manager"],
])("labels the folder command on %s", (platform, label) => {
  expect(fileManagerLabel(platform)).toBe(label);
});

it("offers the command for filesystem folders, including roots and shares", () => {
  for (const path of ["/", "C:\\", "/Photos/Я & #1", "smb://nas/share", "onedrive://account/Photos"]) {
    expect(canOpenInFileManager(path)).toBe(true);
  }
  for (const path of ["", "smb://nas/", "device://phone/DCIM", "amba-bytes:2fff"]) {
    expect(canOpenInFileManager(path)).toBe(false);
  }
});
