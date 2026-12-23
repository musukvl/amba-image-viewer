import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";

type AppInfo = {
  name: string;
  version: string;
  identifier: string;
};

function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [ping, setPing] = useState<string>("");
  const [error, setError] = useState<string>("");

  useEffect(() => {
    invoke<AppInfo>("app_info")
      .then(setInfo)
      .catch((err: unknown) => {
        setError(err instanceof Error ? err.message : String(err));
      });
  }, []);

  async function checkPing() {
    try {
      setError("");
      setPing(await invoke<string>("ping"));
    } catch (err: unknown) {
      setPing("");
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  return (
    <main className="container">
      <h1>Amba</h1>
      <p className="tagline">Image-first file manager</p>
      <p>
        Browse the live filesystem, inspect JPEG metadata, and use XMP sidecars.
        Amba does not import photos and does not use a database.
      </p>

      {info ? (
        <dl className="app-info">
          <div>
            <dt>Application</dt>
            <dd>{info.name}</dd>
          </div>
          <div>
            <dt>Version</dt>
            <dd>{info.version}</dd>
          </div>
          <div>
            <dt>Identifier</dt>
            <dd>{info.identifier}</dd>
          </div>
        </dl>
      ) : (
        <p>Loading application info…</p>
      )}

      <button type="button" onClick={checkPing}>
        Ping backend
      </button>
      {ping ? <p className="status">Backend replied: {ping}</p> : null}
      {error ? <p className="error">{error}</p> : null}
    </main>
  );
}

export default App;
