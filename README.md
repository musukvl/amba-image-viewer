# Amba Image Viewer

Amba is a cross-platform image-first file manager for macOS, Windows, and Ubuntu. It browses the live filesystem, shows JPEG metadata and maps, and uses XMP sidecars. It does not import photos and does not use a database.

Amba is an Electron + React + TypeScript desktop app with a Rust backend for live filesystem browsing, JPEG viewing, metadata, map, and sidecar-aware file operations.

## Repository structure

```mermaid
flowchart TB
  Repo[amba-image-viewer]
  Readme[README.md]
  Frontend[src React UI]
  Shell[electron main process]
  Backend[backend Rust service]
  Repo --> Readme
  Repo --> Frontend
  Repo --> Shell
  Repo --> Backend
```

- `src/` — React + TypeScript frontend
- `electron/` — Electron shell, GPU window, and OS thumbnail access
- `backend/` — Rust backend process
- `assets/logo/` — tiger-and-camera emblem
- `backend/icons/` — generated app icons
- [README.md](README.md) — repository overview

## Stack

- Electron desktop shell with GPU acceleration
- React + TypeScript UI (Vite)
- Rust backend crate in `backend`
- English UI
- Bundle identifier: `com.amba.imageviewer`
- PixiJS image viewer
- Vanilla OpenStreetMap tiles
- Thumbnails: embedded JPEG, then OS thumbnail (`nativeImage.createThumbnailFromPath` on macOS and Windows, freedesktop cache on Ubuntu), then generated tmp cache

## Prerequisites

- [Node.js](https://nodejs.org/) 20 or newer, with npm
- [Rust](https://rustup.rs/) stable

On Ubuntu, Electron needs the usual desktop libraries such as GTK and NSS. The Chromium sandbox helper may also need:

```bash
sudo chown root node_modules/electron/dist/chrome-sandbox
sudo chmod 4755 node_modules/electron/dist/chrome-sandbox
```

If that helper is not configured, development launches with `--no-sandbox`.

## Development

Install JavaScript dependencies:

```bash
npm install
```

Run the desktop app in development mode:

```bash
npm run dev
```

Build the frontend and backend:

```bash
npm run build
```

Run the built app:

```bash
npm start
```

Create a packaged build for the current platform:

```bash
npm run dist
```

Packaged files are written to `release/`.

Run the Rust tests:

```bash
npm run backend:test
```

Measure backend performance on a folder:

```bash
npm run build
node scripts/perf-backend.mjs /home/musuk/Pictures/2026-12-13-lennusadam
```

The frontend talks to the Rust backend through Electron IPC. There is no import step and no photo database.
