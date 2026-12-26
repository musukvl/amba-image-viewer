import { noFilter, type GalleryView } from "../gallery";
import type { useGallery } from "../useGallery";

type Gallery = ReturnType<typeof useGallery>;

function GalleryIcon({ name }: { name: GalleryView | "filter" }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor"
      strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {name === "tiles" ? (
        <>
          {[1.5, 9.5].map(x => (
            <g key={x}>
              <rect x={x} y="2.5" width="5" height="4" rx=".75" />
              <rect x={x} y="9.5" width="5" height="4" rx=".75" />
            </g>
          ))}
        </>
      ) : name === "content" ? (
        <>
          <rect x="1.5" y="1.5" width="4" height="4" rx=".75" />
          <rect x="1.5" y="10.5" width="4" height="4" rx=".75" />
          <path d="M8.5 2.5h6m-6 3h4M1 8h14m-6.5 3h6m-6 3h4" />
        </>
      ) : (
        <path d="M1 2.5A1 1 0 0 1 2 1.5h12a1 1 0 0 1 .75 1.66L9.5 9v5.5l-3-1.6V9L1.25 3.16A1 1 0 0 1 1 2.5Z" />
      )}
    </svg>
  );
}

export function GalleryControls({ gallery, total }: { gallery: Gallery; total: number }) {
  const { active, expanded, setExpanded, view, setView, entries, loading, failed } = gallery;
  return (
    <div className="gallery-controls" role="group" aria-label="Gallery view">
      {active && <span className="gallery-count" role="status">
        {loading ? "Filtering…" : `${entries.length} / ${total}`}
        {failed > 0 && ` · ${failed} unreadable`}
      </span>}
      <div className="tree-views">
        {(["tiles", "content"] as const).map(mode => {
          const label = mode === "tiles" ? "Tiles" : "Content";
          return (
            <button type="button" key={mode} title={label} aria-label={label}
              aria-pressed={view === mode} onClick={() => setView(mode)}>
              <GalleryIcon name={mode} />
            </button>
          );
        })}
      </div>
      <button type="button" title="Filter" aria-label="Filter" aria-expanded={expanded}
        className={active ? "filter-active" : undefined} onClick={() => setExpanded(!expanded)}>
        <GalleryIcon name="filter" />
      </button>
    </div>
  );
}

export function GalleryFilters({ gallery }: { gallery: Gallery }) {
  const { filter, setFilter, setExpanded, active } = gallery;
  return (
    <div className="gallery-filters" role="search" aria-label="Filter photos"
      onKeyDown={event => {
        if (event.key === "Escape") {
          event.preventDefault();
          setExpanded(false);
        }
      }}>
      <input type="search" aria-label="Filename" placeholder="Filename" value={filter.filename}
        spellCheck={false} onChange={event => setFilter({ ...filter, filename: event.target.value })} />
      <div role="group" aria-label="GPS">
        GPS
        {(["any", "with", "without"] as const).map(gps => (
          <button type="button" key={gps} aria-pressed={filter.gps === gps}
            onClick={() => setFilter({ ...filter, gps })}>
            {{ any: "Any", with: "With GPS", without: "No GPS" }[gps]}
          </button>
        ))}
      </div>
      <div role="group" aria-label="Rating">
        Rate
        {[null, 0, 1, 2, 3, 4, 5].map(rating => (
          <button type="button" key={rating ?? "any"} aria-pressed={filter.rating === rating}
            onClick={() => setFilter({ ...filter, rating })}>
            {rating == null ? "Any" : rating === 0 ? "None" : `${rating}★`}
          </button>
        ))}
      </div>
      <button type="button" disabled={!active} onClick={() => setFilter(noFilter)}>Clear</button>
    </div>
  );
}
