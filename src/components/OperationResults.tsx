import { useEffect, useRef, useState } from "react";
import { formatPath } from "../format";
import type { FileOutcome } from "../types";

export type OperationReport = { title: string; outcomes: FileOutcome[]; instructions: string };

function describe(result: FileOutcome) {
  if (result.status === "failed") return "Failed";
  if (result.status === "skipped") return "Skipped";
  switch (result.step) {
    case "move": return "Moved";
    case "copy": return "Copied";
    case "delete": return "Deleted";
    case "trash": return "Moved to Trash";
    case "writeXmp": case "writeJpeg": case "migrateLegacy": return "Saved";
    default: return "Completed";
  }
}

export function outcomeLines(result: FileOutcome) {
  const lines = [describe(result) + " · " + formatPath(result.path)];
  if (result.destination) lines.push("Destination · " + formatPath(result.destination));
  if (result.status === "failed") {
    lines.push([result.step, result.code, result.error].filter(Boolean).join(" · "));
  }
  for (const path of result.recoveryPaths) lines.push("Recover from · " + formatPath(path));
  return lines;
}

export function OperationResults({ outcomes, instructions }: { outcomes: FileOutcome[]; instructions?: string }) {
  const [copyStatus, setCopyStatus] = useState("");
  async function copy() {
    try {
      const rows = outcomes.map(row => outcomeLines(row).join("\n"));
      await navigator.clipboard.writeText([instructions, ...rows].filter(Boolean).join("\n\n"));
      setCopyStatus("Copied");
    } catch {
      setCopyStatus("Select the text and copy it manually.");
    }
  }
  return <>
    <button type="button" onClick={() => void copy()}>Copy results</button>
    <span role="status"> {copyStatus}</span>
    <ol className="operation-results">
      {outcomes.map((row, i) => <li key={i} data-status={row.status}>
        {outcomeLines(row).map((line, j) => <div key={j}>{line}</div>)}
      </li>)}
    </ol>
  </>;
}

export function ResultsDialog({ reports, onHide, onDismiss }: {
  reports: OperationReport[]; onHide: () => void; onDismiss: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  return <dialog ref={ref} className="dialog results-dialog" aria-label="File operation results" onCancel={onHide}>
    <div className="results-body">
      {reports.map((report, i) => <section key={reports.length - i}>
        <h2>{report.title}</h2>
        <p>{report.instructions}</p>
        <OperationResults outcomes={report.outcomes} instructions={report.instructions} />
      </section>)}
    </div>
    <div className="dialog-actions">
      <button type="button" onClick={onDismiss}>Dismiss all results</button>
      <button type="button" autoFocus onClick={onHide}>Hide</button>
    </div>
  </dialog>;
}
