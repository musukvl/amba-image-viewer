import { Children, type ReactNode } from "react";
import { formatBytes, formatPath, formatTime } from "../format";
import { hasGps, type Summary } from "../gallery";
import type { FileMetadata, Histogram } from "../types";
import { HistogramView } from "./HistogramView";
import { MetadataFields } from "./MetadataFields";

type MetadataPanelProps = {
  metadata: FileMetadata | null;
  fileName?: string;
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
  const value = Number(rating);
  if (!Number.isFinite(value) || value < 0 || value > 5) {
    return rating;
  }
  return "★".repeat(Math.round(value)) || null;
}

function GpsRow({ latitude, longitude }: Pick<FileMetadata, "latitude" | "longitude">) {
  if (latitude == null || longitude == null || !hasGps({ latitude, longitude })) {
    return <Row label="GPS" value="No data" />;
  }
  const lat = `${Math.abs(latitude).toFixed(5)}° ${latitude < 0 ? "S" : "N"}`;
  const lon = `${Math.abs(longitude).toFixed(5)}° ${longitude < 0 ? "W" : "E"}`;
  const query = encodeURIComponent(`${latitude},${longitude}`);
  return (
    <div className="meta-row">
      <dt>GPS</dt>
      <dd className="wrap">
        <a
          href={`https://www.google.com/maps/search/?api=1&query=${query}`}
          target="_blank"
          rel="noreferrer"
          title="Open in Google Maps"
        >
          {`${lat}, ${lon}`}
        </a>
      </dd>
    </div>
  );
}

export function PhotoSummary({ metadata, fileName }: { metadata: Summary; fileName?: string }) {
  const stars = ratingStars(metadata.rating);
  const shot = [
    metadata.exposureTime,
    metadata.fNumber,
    metadata.iso && `ISO ${metadata.iso}`,
  ].filter(Boolean).join(" · ");

  return (
    <Section>
      {fileName && <Row label="Filename" value={fileName} wrap />}
      {stars ? (
        <div className="meta-row meta-rating">
          <dt>Rate</dt>
          <dd title={metadata.rating ?? undefined} aria-label={`Rating ${metadata.rating}`}>{stars}</dd>
        </div>
      ) : (
        <Row label="Rate" value="none" />
      )}
      <Row label="Date Taken" value={metadata.dateTimeOriginal || "No data"} />
      <GpsRow latitude={metadata.latitude} longitude={metadata.longitude} />
      <Row label="Shot" value={shot || "No data"} />
    </Section>
  );
}

export function MetadataPanel({
  metadata,
  fileName,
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

  const make = metadata.cameraMake?.trim() ?? "";
  const model = metadata.cameraModel?.trim() ?? "";
  const camera = `${model} `.toLowerCase().startsWith(`${make} `.toLowerCase())
    ? model
    : [make, model].filter(Boolean).join(" ");

  return (
    <dl className="meta-list">
      {metadata.isJpeg ? <PhotoSummary metadata={metadata} fileName={fileName ?? metadata.name} /> : null}
      {metadata.isJpeg && (camera || metadata.lensModel || metadata.focalLength) ? (
        <Section>
          <Row label="Camera" value={camera} />
          <Row label="Lens" value={metadata.lensModel} />
          <Row label="Focal" value={metadata.focalLength} />
        </Section>
      ) : null}
      <Section>
        <Row label="Created" value={formatTime(metadata.createdMs)} />
        <Row label="Modified" value={formatTime(metadata.modifiedMs)} />
      </Section>
      <Section>
        {!metadata.isJpeg ? <Row label="Name" value={metadata.name} /> : null}
        <Row label="Path" value={formatPath(metadata.path)} />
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
        <Row label="Sidecar" value={metadata.sidecarPath && formatPath(metadata.sidecarPath)} />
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
          {metadata.description && (
            <Section><Row label="Description" value={metadata.description} wrap /></Section>
          )}
          {metadata.keywords.length > 0 && (
            <Section><Row label="Keywords" value={metadata.keywords.join(", ")} wrap /></Section>
          )}
        </>
      ) : null}
      {!metadata.isDir && (metadata.isJpeg || /\.(arw|xmp)$/i.test(metadata.name)) && (
        <Section><MetadataFields key={metadata.path} metadata={metadata} /></Section>
      )}
    </dl>
  );
}
