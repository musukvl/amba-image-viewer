type StatusBarProps = {
  status: string;
  statusKind: "info" | "error";
  appLabel: string;
  reportCount: number;
  onResults: () => void;
};

export function StatusBar({ status, statusKind, appLabel, reportCount, onResults }: StatusBarProps) {
  return (
    <footer
      className={`status-bar${statusKind === "error" ? " error" : ""}`}
      aria-label="Status bar"
    >
      <span className="status-text">{status}</span>
      {reportCount > 0 && <button className="status-results" onClick={onResults}>
        View results ({reportCount})
      </button>}
      <span className="status-app">{appLabel}</span>
    </footer>
  );
}
