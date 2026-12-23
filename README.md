# Amba Image Viewer

Amba is a cross-platform image-first file manager for macOS, Windows, and Ubuntu. It browses the live filesystem, shows JPEG metadata and maps, and uses XMP sidecars. It does not import photos and does not use a database.

Implementation has not started. The product and architecture contract lives in [spec/SPEC.md](spec/SPEC.md).

## Repository structure

```mermaid
flowchart TB
  Repo[amba-image-viewer]
  Spec[spec/SPEC.md]
  Readme[README.md]
  Repo --> Spec
  Repo --> Readme
```

- [spec/SPEC.md](spec/SPEC.md) — v1 specification
- [README.md](README.md) — repository overview

## Intended stack

- Tauri desktop shell
- React + TypeScript UI
- PixiJS image viewer
- Online OpenStreetMap tiles

## Development

There is no application code yet, so there is nothing to build or run. After implementation starts, this README will include setup, build, and run steps for the common development case.
