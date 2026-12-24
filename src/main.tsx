import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { PositionEditor } from "./PositionEditor";
import { AppErrorBoundary } from "./components/AppErrorBoundary";
import "./App.css";

const editor = new URLSearchParams(window.location.search).get("editor");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <AppErrorBoundary>
      {editor === "position" ? <PositionEditor /> : <App />}
    </AppErrorBoundary>
  </React.StrictMode>,
);
