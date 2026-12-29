import { useMemo, useState, type ReactNode } from "react";
import { createLowlight } from "lowlight";
import type { RootContent } from "hast";
import xml from "highlight.js/lib/languages/xml";
import yaml from "highlight.js/lib/languages/yaml";
import json from "highlight.js/lib/languages/json";

const syntax = createLowlight({ xml, yaml, json });

// Render tokens as text and spans only, including for untrusted XML and HTML-like values.
function token(node: RootContent, index: number): ReactNode {
  if (node.type === "text") return node.value;
  if (node.type !== "element") return null;
  const classes = node.properties.className;
  return <span key={index} className={Array.isArray(classes) ? classes.join(" ") : undefined}>
    {node.children.map(token)}
  </span>;
}

function highlight(text: string, format: string): ReactNode {
  // Avoid constructing a large token tree for embedded previews and long logs.
  if (text.length > 128 * 1024 || !syntax.registered(format)) return text;
  try {
    return syntax.highlight(format, text).children.map(token);
  } catch {
    return text;
  }
}

type Props = {
  format: string;
  data: { text: string; truncated: boolean } | null;
  error: string | null;
  onOpenWith?: () => void;
};

export default function TextViewer({ format, data, error, onOpenWith }: Props) {
  const [wrap, setWrap] = useState(true);
  const content = useMemo(() => data && highlight(data.text, format), [data, format]);
  return (
    <div className="text-viewer">
      <div className="viewer-toolbar">
        <span className="text-format">{format === "text" ? "Text" : format.toUpperCase()}</span>
        <span>Read-only</span>
        <label><input type="checkbox" checked={wrap} onChange={event => setWrap(event.target.checked)} />Wrap lines</label>
        {onOpenWith && <button type="button" onClick={onOpenWith}>Open with…</button>}
      </div>
      {error ? <div role="alert">{error}</div>
        : !data ? <div role="status">Loading text…</div>
        : !data.text ? <div role="status">Empty file</div>
        : <>
          {data.truncated && <div role="status">Showing the first 1 MiB.</div>}
          <pre className={wrap ? "wrap" : ""} tabIndex={0} aria-label="Text preview"
            onKeyDown={event => {
              if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a") {
                event.preventDefault();
                window.getSelection()?.selectAllChildren(event.currentTarget);
              }
            }}><code>{content}</code></pre>
        </>}
    </div>
  );
}
