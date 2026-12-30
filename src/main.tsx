import React from "react";
import ReactDOM from "react-dom/client";
import { AppErrorBoundary } from "./components/AppErrorBoundary";
import { errorMessage, renderJpg } from "./backend";
import "./App.css";

const params = new URLSearchParams(window.location.search);
if (params.has("render")) {
  void renderJpg().then(
    result => window.amba!.invoke("render_done", { output: result?.exportedPath }),
    error => window.amba!.invoke("render_done", { error: errorMessage(error) }),
  );
} else {
  const Root = params.get("editor") === "position"
    ? (await import("./PositionEditor")).PositionEditor
    : (await import("./App")).default;
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <AppErrorBoundary><Root /></AppErrorBoundary>
    </React.StrictMode>,
  );
}
