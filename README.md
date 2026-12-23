# Amba Image Viewer

Amba is a cross-platform image-first file manager for macOS, Windows, and Ubuntu. It browses the live filesystem, shows JPEG metadata and maps, and uses XMP sidecars. It does not import photos and does not use a database.

The product and architecture contract lives in [spec/SPEC.md](spec/SPEC.md). The current code is a Tauri 2 + React + TypeScript desktop shell named **Amba**. File browsing, viewing, and metadata features are not implemented yet.

## Repository structure

```mermaid
flowchart TB
  Repo[amba-image-viewer]
  Spec[spec/SPEC.md]
  Readme[README.md]
  Frontend[src React UI]
  Backend[src-tauri Rust backend]
  Repo --> Spec
  Repo --> Readme
  Repo --> Frontend
  Repo --> Backend
```

- [spec/SPEC.md](spec/SPEC.md) — v1 specification
- `src/` — React + TypeScript frontend
- `src-tauri/` — Tauri 2 / Rust backend
- [README.md](README.md) — repository overview

## Stack

- Tauri 2 desktop shell
- React + TypeScript UI (Vite)
- Rust backend crate in `src-tauri`
- English UI
- Bundle identifier: `com.amba.imageviewer`

PixiJS and OpenStreetMap tiles are specified for later work.

## Prerequisites

- [Node.js](https://nodejs.org/) 20 or newer, with npm
- [Rust](https://rustup.rs/) stable
- Platform libraries required by Tauri 2. On Ubuntu:

```bash
sudo apt update
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

See the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for macOS and Windows.

## Development

Install JavaScript dependencies:

```bash
npm install
```

Run the desktop app in development mode:

```bash
npm run tauri dev
```

Build the frontend only:

```bash
npm run build
```

Build a desktop bundle:

```bash
npm run tauri build
```

The frontend talks to the Rust backend through Tauri IPC. The scaffold exposes `app_info` and `ping` commands so that path can be verified before later features are added.
