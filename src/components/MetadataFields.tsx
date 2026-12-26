import { useEffect, useState } from "react";
import { errorMessage, readMetadataFields } from "../backend";
import type { FileMetadata, MetadataGroup } from "../types";

function FieldValue({ value }: { value: string }) {
  if (value.length > 256) {
    return (
      <details>
        <summary>Show value ({value.length.toLocaleString()} characters)</summary>
        {value}
      </details>
    );
  }
  return value || <span className="placeholder">Empty</span>;
}

export function FieldList({ groups }: { groups: MetadataGroup[] }) {
  const [query, setQuery] = useState("");
  const search = query.trim().toLowerCase();
  const results = groups.map(group => {
    if (!search || `${group.kind} ${group.source}`.toLowerCase().includes(search)) return group;
    return {
      ...group,
      fields: group.fields.filter(({ name, value }) =>
        name.toLowerCase().includes(search) || value.toLowerCase().includes(search)),
    };
  });
  if (!groups.length) return <span className="placeholder">No EXIF or XMP fields found.</span>;
  return (
    <div className="field-list">
      <input type="search" aria-label="Search EXIF and XMP" placeholder="Search EXIF and XMP"
        value={query} onChange={event => setQuery(event.target.value)} />
      {search && !results.some(group => group.fields.length > 0) && (
        <p className="placeholder">No matching fields.</p>
      )}
      {results.map(({ kind, source, fields, warnings }, index) =>
        fields.length || warnings.length ? (
          <details key={index} open>
            <summary>
              <strong>{kind}</strong> ({fields.length}) <span>{source}</span>
            </summary>
            {warnings.map((warning, i) => <p className="thumb-error" key={i}>{warning}</p>)}
            <dl>
              {fields.map(({ name, value }, i) => (
                <div className="field-row" key={i}>
                  <dt>{name}</dt>
                  <dd><FieldValue value={value} /></dd>
                </div>
              ))}
            </dl>
          </details>
        ) : null,
      )}
    </div>
  );
}

export function MetadataFields({ metadata }: { metadata: FileMetadata }) {
  const [groups, setGroups] = useState<MetadataGroup[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    setGroups(null);
    setError("");
    // Skip transient selections while stepping through photos on a network drive.
    const timer = window.setTimeout(() => {
      void readMetadataFields(metadata.path).then(
        result => { if (active) setGroups(result); },
        err => { if (active) setError(errorMessage(err)); },
      );
    }, 120);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [metadata]);
  if (error) return <span className="thumb-error">{error}</span>;
  if (!groups) return <span className="placeholder">Reading EXIF and XMP…</span>;
  return <FieldList groups={groups} />;
}
