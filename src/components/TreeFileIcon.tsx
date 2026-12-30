import { hasViewerExtension, textFormat } from "../selection";
import type { FolderEntry } from "../types";

function fileGlyph({ name, isJpeg, isArw }: FolderEntry) {
  if (isArw || /\.arw$/i.test(name)) {
    return (
      <>
        <circle cx="8" cy="8" r="6.25" />
        <path d="M2.2 5.7h7.1M7.1 1.9l3.55 6.1M12.9 4.2l-3.6 6.1M13.8 10.3H6.7M8.9 14.1 5.35 8M3.1 11.8l3.6-6.1" />
      </>
    );
  }
  if (/\.amba$/i.test(name)) {
    return <path d="M1.5 5h3m3 0h7M1.5 11h7m3 0h3M4.5 3.5h3v3h-3zM8.5 9.5h3v3h-3z" />;
  }
  if (/\.xmp$/i.test(name)) {
    return (
      <>
        <path d="M2 2h6l6.5 6.5-6 6L2 8Z" />
        <circle cx="5.5" cy="5.5" r=".9" />
      </>
    );
  }
  if (isJpeg || (hasViewerExtension(name) && !textFormat(name))) {
    return (
      <>
        <rect x="1.5" y="2.5" width="13" height="11" rx="1.5" />
        <circle cx="5" cy="6" r="1" fill="currentColor" stroke="none" />
        <path d="m2 12 3.5-3.5 2 2 3.5-4 3.5 4" />
      </>
    );
  }
  return <path d="M3 1.5h6l4 4v9H3zM9 1.5v4h4" />;
}

export function TreeFileIcon({ entry }: { entry: FolderEntry }) {
  return (
    <svg className="tree-file-icon" viewBox="0 0 16 16" aria-hidden="true">
      {fileGlyph(entry)}
    </svg>
  );
}
