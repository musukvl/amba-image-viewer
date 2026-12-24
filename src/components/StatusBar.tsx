type StatusBarProps = {
  status: string;
  statusKind: "info" | "error";
  appLabel: string;
};

export function StatusBar({ status, statusKind, appLabel }: StatusBarProps) {
  return (
    <footer
      className={`status-bar${statusKind === "error" ? " error" : ""}`}
      aria-label="Status bar"
    >
      <span className="status-text">{status}</span>
      <span className="status-app">{appLabel}</span>
    </footer>
  );
}
