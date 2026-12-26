import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { MetadataPanel } from "./components/MetadataPanel";
import { FieldList } from "./components/MetadataFields";
import type { FileMetadata } from "./types";

function render(overrides: Partial<FileMetadata>, selectionCount = 1) {
  const metadata = {
    name: "photo.jpg", isJpeg: true, keywords: [], size: 1024, ...overrides,
  } as FileMetadata;
  return renderToStaticMarkup(createElement(MetadataPanel, {
    metadata, selectionCount, folderSummary: null,
  }));
}

describe("Image info", () => {
  it.each([
    ["SONY", "ILCE-6700", "SONY ILCE-6700"],
    ["Canon", "Canon EOS R5", "Canon EOS R5"],
    [null, "ILCE-6700", "ILCE-6700"],
    ["SONY", null, "SONY"],
  ])("combines camera make %s and model %s in one row", (cameraMake, cameraModel, expected) => {
    const html = render({ cameraMake, cameraModel });
    expect(html).toContain(`<dt>Camera</dt><dd title="${expected}">${expected}</dd>`);
    expect(html).not.toMatch(/<dt>(Make|Model)<\/dt>/);
  });

  it("summarizes the photo above the camera details and links the original coordinates", () => {
    const html = render({
      rating: "4", dateTimeOriginal: "2025-01-25 18:10:08", cameraMake: "SONY",
      latitude: -12.3456789, longitude: -98.7654321,
      exposureTime: "1/25 s", fNumber: "f/5.6", iso: "100",
    });
    expect(html.replace(/<[^>]+>/g, " ")).toMatch(
      /photo\.jpg.*★★★★.*2025-01-25 18:10:08.*12\.34568° S, 98\.76543° W.*1\/25 s · f\/5\.6 · ISO 100.*SONY.*Histogram/,
    );
    expect(html).toContain("<dt>Rate</dt>");
    expect(html).toContain(">★★★★<");
    expect(html).toContain("<dt>GPS</dt>");
    expect(html).toContain('href="https://www.google.com/maps/search/?api=1&amp;query=-12.3456789%2C-98.7654321"');
    expect(html).toContain('target="_blank"');
  });

  it("treats zero coordinates as valid and shows available shot parameters", () => {
    const html = render({ latitude: 0, longitude: 0, iso: "800" });
    expect(html).toContain("0.00000° N, 0.00000° E");
    expect(html).toContain(">ISO 800<");
  });

  it.each([null, "0"])("shows none for an unset rating (%s)", (rating) => {
    const html = render({ rating });
    expect(html).toContain('<dt>Rate</dt><dd title="none">none</dd>');
    expect(html).not.toMatch(/[★☆]/);
  });

  it.each([[null, null], [null, 5], [12, null], [91, 1], [1, -181]])(
    "shows GPS without a link for incomplete or invalid coordinates (%s, %s)", (latitude, longitude) => {
      const html = render({ latitude, longitude });
      expect(html).toContain('<dt>GPS</dt><dd title="No data">No data</dd>');
      expect(html).not.toContain("google.com");
    },
  );

  it("keeps folder and multi-selection views separate from the summary", () => {
    expect(render({ isJpeg: false, isDir: true })).not.toContain("<dt>GPS</dt>");
    expect(render({}, 2)).not.toContain("Filename");
  });

  it("labels embedded and sidecar fields, keeps repeated values and escapes markup", () => {
    const html = renderToStaticMarkup(createElement(FieldList, { groups: [
      { kind: "EXIF", source: "photo.jpg", warnings: [], fields: [
        { name: "Artist", value: "Sample" }, { name: "MakerNote", value: "ab".repeat(256) },
      ] },
      { kind: "XMP", source: "photo.jpg", warnings: [], fields: [
        { name: "dc:subject[1]", value: "<b>One</b>" }, { name: "dc:subject[2]", value: "Two" },
      ] },
      { kind: "XMP", source: "photo.xmp", warnings: ["Partial data"], fields: [
        { name: "dc:subject[1]", value: "Three" },
      ] },
    ] }));
    expect(html).toContain("Search EXIF and XMP");
    expect(html).toContain("photo.xmp");
    expect(html).toContain("Partial data");
    expect(html).toContain("&lt;b&gt;One&lt;/b&gt;");
    expect(html).toContain("Show value");
    expect(html).toContain("ab".repeat(256));
    expect(html.match(/dc:subject/g)).toHaveLength(3);
  });
});
