import { formatBytes, formatTime } from "../format";
import type { FileMetadata } from "../types";

type MetadataPanelProps = {
  metadata: FileMetadata | null;
  selectionCount: number;
  folderSummary: string | null;
  selectedGeoCount?: number;
};

function Row({ label, value }: { label: string; value: string | null | undefined }) {
  if (!value) {
    return null;
  }
  return (
    <div>
      <dt>{label}</dt>
      <dd title={value}>{value}</dd>
    </div>
  );
}

export function MetadataPanel({
  metadata,
  selectionCount,
  folderSummary,
  selectedGeoCount,
}: MetadataPanelProps) {
  if (selectionCount > 1) {
    return (
      <dl className="meta-list">
        <Row label="Selected" value={`${selectionCount} items`} />
        {selectedGeoCount != null ? (
          <Row label="GPS" value={`${selectedGeoCount} geotagged`} />
        ) : null}
      </dl>
    );
  }

  if (!metadata) {
    return <p className="placeholder">{folderSummary ?? "No selection"}</p>;
  }

  return (
    <dl className="meta-list">
      <Row label="Name" value={metadata.name} />
      <Row label="Path" value={metadata.path} />
      <Row label="Size" value={formatBytes(metadata.size)} />
      <Row label="Created" value={formatTime(metadata.createdMs)} />
      <Row label="Modified" value={formatTime(metadata.modifiedMs)} />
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
          <Row label="Taken" value={metadata.dateTimeOriginal} />
          <Row label="Make" value={metadata.cameraMake} />
          <Row label="Model" value={metadata.cameraModel} />
          <Row label="Lens" value={metadata.lensModel} />
          <Row label="Exposure" value={metadata.exposureTime} />
          <Row label="F-number" value={metadata.fNumber} />
          <Row label="ISO" value={metadata.iso} />
          <Row label="Focal" value={metadata.focalLength} />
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
          <Row label="Description" value={metadata.description} />
          <Row label="Rating" value={metadata.rating} />
          <Row label="Label" value={metadata.label} />
          <Row
            label="Keywords"
            value={metadata.keywords.length ? metadata.keywords.join(", ") : null}
          />
          {metadata.xmpError ? <Row label="XMP" value={metadata.xmpError} /> : null}
        </>
      ) : metadata.xmpError ? (
        <Row label="XMP" value={metadata.xmpError} />
      ) : null}
    </dl>
  );
}
