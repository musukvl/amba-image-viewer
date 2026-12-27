import { expect, it } from "vitest";
import { actionsFor } from "./storage";
import { isFolderAncestor, locationKey, pathsEqual, rebasePath } from "./format";

it("folds host and drive identities without folding remote folder names", () => {
  expect(pathsEqual("smb://NAS/Share/A", "smb://nas/Share/A")).toBe(true);
  expect(pathsEqual("smb://NAS/Share/A", "smb://nas/share/A")).toBe(false);
  expect(isFolderAncestor("smb://NAS/Share/A", "smb://nas/Share/a/child")).toBe(false);
  expect(rebasePath("smb://NAS/Share/A/p", "smb://nas/Share/A", "smb://nas/Share/B")).toBe("smb://nas/Share/B/p");
  expect(locationKey("z:/photos")).toBe("Z:\\photos");
  expect(pathsEqual("z:/photos", "Z:\\Photos")).toBe(false);
});

it("uses the provider's actions for children and protects roots outside the active folder", () => {
  const capabilities = actionsFor("device://test");
  const location = { provider: "portable" as const, displayPath: "/media/phone", identity: "/media/phone",
    parent: "/media", revision: "a", capabilities, children: capabilities };
  expect(actionsFor("/media/phone/image.jpg", location).position).toBe(false);
  for (const root of ["/", "C:\\", "smb://NAS", "smb://nas/Share", "/Volumes/Card"]) {
    expect(actionsFor(root, undefined, undefined, new Set(["/Volumes/Card"])).remove).toBe(false);
  }
  expect(actionsFor("smb://nas").create).toBe(false);
  expect(actionsFor("smb://nas/Share").create).toBe(true);
  expect(actionsFor("device://test/DCIM").openWith).toBe(false);
});

it("allows only copying out of OneDrive, including inactive tree rows", () => {
  for (const root of ["onedrive://user@example.com", "/run/user/5/gvfs/onedrive:host=example.com,user=user"]) {
    expect(actionsFor(root).transfer).toBe(false);
    expect(actionsFor(root).create).toBe(false);
    expect(actionsFor(root + "/OneDrive/Я.jpg")).toEqual({
      transfer: true, create: false, rename: false, remove: false, position: false, openWith: false,
    });
  }
  expect(actionsFor("/home/user/OneDrive/photos").remove).toBe(true);
});
