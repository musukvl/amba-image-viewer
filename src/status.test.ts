import { describe, expect, it } from "vitest";
import {
  folderName,
  gpsScanStatus,
  operationsStatus,
  readingMetadataStatus,
} from "./status";

describe("gpsScanStatus", () => {
  it("names the folder being scanned", () => {
    expect(folderName("/home/musuk/Pictures")).toBe("Pictures");
    expect(folderName("smb://nas/photo/%D0%AF%20here/")).toBe("Я here");
    expect(folderName("smb://musukbox.local/photo/raw/2026-09-14-sail")).toBe(
      "2026-09-14-sail",
    );
    expect(gpsScanStatus("/home/musuk/Pictures/2026-12-13-lennusadam")).toBe(
      "scanning folder 2026-12-13-lennusadam for gps",
    );
  });

  it("joins current operations and reports metadata reads", () => {
    expect(readingMetadataStatus("XXXX.jpeg")).toBe("reading XXXX.jpeg metadata");
    expect(
      operationsStatus({
        gps: "scanning folder sail for gps",
        metadata: "reading XXXX.jpeg metadata",
      }),
    ).toBe("scanning folder sail for gps · reading XXXX.jpeg metadata");
    expect(operationsStatus({})).toBeNull();
  });
});
