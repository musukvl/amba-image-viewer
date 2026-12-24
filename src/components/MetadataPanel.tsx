import { Children, type ReactNode } from "react";
import { formatBytes, formatTime } from "../format";
import type { FileMetadata, Histogram } from "../types";
import { HistogramView } from "./HistogramView";

type MetadataPanelProps = {
  metadata: FileMetadata | null;
  selectionCount: number;
  folderSummary: string | null;
  selectedGeoCount?: number;
  folderItemCount?: number;
  folderJpegCount?: number;
  histogram?: Histogram | null;
  histogramError?: string | null;
  histogramLoading?: boolean;
};

function Row({
  label,
  value,
  wrap = false,
}: {
  label: string;
  value: string | null | undefined;
  wrap?: boolean;
}) {
  if (!value) {
    return null;
  }
  return (
    <div className="meta-row">
      <dt>{label}</dt>
      <dd className={wrap ? "wrap" : undefined} title={value}>
        {value}
      </dd>
    </div>
  );
}

function Section({ children }: { children: ReactNode }) {
  const items = Children.toArray(children);
  if (items.length === 0) {
    return null;
  }
  return <div className="meta-section">{items}</div>;
}

function ratingStars(rating: string | null): string | null {
  if (!rating) {
    return null;
  }
  const value = Number(rating);
  if (!Number.isFinite(value) || value < 0 || value > 5) {
    return rating;
  }
  const filled = Math.round(value);
  return `${"★".repeat(filled)}${"☆".repeat(5 - filled)}`;
}

export function MetadataPanel({
  metadata,
  selectionCount,
  folderSummary,
  selectedGeoCount,
  folderItemCount,
  folderJpegCount,
  histogram,
  histogramError,
  histogramLoading,
}: MetadataPanelProps) {
  if (selectionCount > 1) {
    return (
      <dl className="meta-list">
        <Section>
          <Row label="Selected" value={`${selectionCount} items`} />
          {selectedGeoCount != null ? (
            <Row label="GPS" value={`${selectedGeoCount} geotagged`} />
          ) : null}
        </Section>
      </dl>
    );
  }

  if (!metadata) {
    return <p className="placeholder">{folderSummary ?? "No selection"}</p>;
  }

  const stars = ratingStars(metadata.rating);

  return (
    <dl className="meta-list">
      {metadata.isJpeg ? (
        <Section>
          <Row label="Make" value={metadata.cameraMake} />
          <Row label="Model" value={metadata.cameraModel} />
          <Row label="Lens" value={metadata.lensModel} />
          <Row label="Exposure" value={metadata.exposureTime} />
          <Row label="F-number" value={metadata.fNumber} />
          <Row label="ISO" value={metadata.iso} />
          <Row label="Focal" value={metadata.focalLength} />
        </Section>
      ) : null}
      <Section>
        {metadata.isJpeg ? <Row label="Taken" value={metadata.dateTimeOriginal} /> : null}
        <Row label="Created" value={formatTime(metadata.createdMs)} />
        <Row label="Modified" value={formatTime(metadata.modifiedMs)} />
      </Section>
      <Section>
        <Row label="Name" value={metadata.name} />
        <Row label="Path" value={metadata.path} />
        <Row label="Size" value={formatBytes(metadata.size)} />
        {metadata.isDir ? (
          <>
            <Row
              label="Items"
              value={folderItemCount != null ? String(folderItemCount) : null}
            />
            <Row
              label="Photoshots"
              value={folderJpegCount != null ? String(folderJpegCount) : null}
            />
          </>
        ) : null}
        <Row label="Sidecar" value={metadata.sidecarPath} />
        {metadata.isJpeg ? (
          <>
            <Row
              label="Size px"
              value={
                metadata.width && metadata.height
                  ? `${metadata.width} × ${metadata.height}`
                  : null
              }
            />
            <Row label="Color" value={metadata.colorSpace} />
            <Row
              label="Bit depth"
              value={metadata.bitDepth != null ? String(metadata.bitDepth) : null}
            />
            <Row label="Orientation" value={metadata.orientation} />
            <Row label="Software" value={metadata.software} />
            <Row
              label="Latitude"
              value={metadata.latitude != null ? String(metadata.latitude) : null}
            />
            <Row
              label="Longitude"
              value={metadata.longitude != null ? String(metadata.longitude) : null}
            />
            <Row
              label="Altitude"
              value={metadata.altitude != null ? String(metadata.altitude) : null}
            />
            <Row label="Title" value={metadata.title} />
            <Row label="Label" value={metadata.label} />
          </>
        ) : null}
        {metadata.xmpError ? <Row label="XMP" value={metadata.xmpError} /> : null}
      </Section>
      {metadata.isJpeg && selectionCount === 1 ? (
        <Section>
          <HistogramView
            histogram={histogram ?? null}
            error={histogramError ?? null}
            loading={Boolean(histogramLoading)}
          />
        </Section>
      ) : null}
      {metadata.isJpeg ? (
        <>
          <Section>
            <Row label="Description" value={metadata.description} wrap />
          </Section>
          <Section>
            <Row
              label="Keywords"
              value={metadata.keywords.length ? metadata.keywords.join(", ") : null}
              wrap
            />
          </Section>
          {stars ? (
            <Section>
              <div className="meta-row meta-rating">
                <dt>Rating</dt>
                <dd title={metadata.rating ?? undefined} aria-label={`Rating ${metadata.rating}`}>
                  {stars}
                </dd>
              </div>
            </Section>
          ) : null}
        </>
      ) : null}
    </dl>
  );
}
