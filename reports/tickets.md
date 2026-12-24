# Review and performance tickets

Date: 2026-12-24  
Sources: [code-review.md](code-review.md), [performance.md](performance.md)

Amba now runs as an Electron app. Earlier P0 file-loss, viewer, and watcher defects were already fixed on the previous shell. Remaining work should be verified on Electron.

## Implemented

| Issue | Ticket | Status |
| --- | --- | --- |
| [#55](https://github.com/musukvl/amba-image-viewer/issues/55) | Prevent same-folder copy and paste from erasing files | Done |
| [#56](https://github.com/musukvl/amba-image-viewer/issues/56) | Never let Trash, Cut or Copy target the open folder by accident | Done |
| [#57](https://github.com/musukvl/amba-image-viewer/issues/57) | Make Replace safe: copy first, then move the old item to Trash | Done |
| [#58](https://github.com/musukvl/amba-image-viewer/issues/58) | Make the photo viewer work under the production CSP | Done on Tauri; Electron no longer uses that CSP path |
| [#59](https://github.com/musukvl/amba-image-viewer/issues/59) | Fix PixiJS cleanup crash and add an error boundary | Done |
| [#60](https://github.com/musukvl/amba-image-viewer/issues/60) | Stop the folder watcher reacting to Amba's own reads | Done |
| [#62](https://github.com/musukvl/amba-image-viewer/issues/62) | Run backend commands off the main thread, with request sequencing | Done |
| [#63](https://github.com/musukvl/amba-image-viewer/issues/63) | Keep the grid visible during selection and map clicks | Done |
| [#64](https://github.com/musukvl/amba-image-viewer/issues/64) | Skip sidecars that are already covered by a selected JPEG | Done |
| [#65](https://github.com/musukvl/amba-image-viewer/issues/65) | Replace window.confirm with a dialog that lists the items | Done |
| [#66](https://github.com/musukvl/amba-image-viewer/issues/66) | Enable in-app drag and drop on Windows | Done in UI; needs a Windows check |
| [#68](https://github.com/musukvl/amba-image-viewer/issues/68) | Apply EXIF orientation to thumbnails | Done |
| [#69](https://github.com/musukvl/amba-image-viewer/issues/69) | Reload thumbnails and the open photo when files change | Done |
| [#71](https://github.com/musukvl/amba-image-viewer/issues/71) | Read GPS without full metadata for folder maps | Done |
| [#75](https://github.com/musukvl/amba-image-viewer/issues/75) | Remove unused file plugin, asset protocol and unused commands | Done; Tauri shell removed |
| [#76](https://github.com/musukvl/amba-image-viewer/issues/76) | Show tree, watcher and transfer errors in the status bar | Done |
| [#77](https://github.com/musukvl/amba-image-viewer/issues/77) | Decode XMP entities and report damaged sidecars | Done |
| [#78](https://github.com/musukvl/amba-image-viewer/issues/78) | Fit the map to distant photos and across the 180° line | Done |
| [#80](https://github.com/musukvl/amba-image-viewer/issues/80) | Use one sort order for the tree, grid and range selection | Done |
| [#81](https://github.com/musukvl/amba-image-viewer/issues/81) | Allow only one transfer at a time, and block shortcuts behind dialogs | Done |
| [#82](https://github.com/musukvl/amba-image-viewer/issues/82) | Preserve dates and symlinks when copying | Done |
| [#83](https://github.com/musukvl/amba-image-viewer/issues/83) | Use a private, per-user thumbnail cache | Done |
| [#84](https://github.com/musukvl/amba-image-viewer/issues/84) | Accept only Amba's own items in drag and drop | Done |
| [#89](https://github.com/musukvl/amba-image-viewer/issues/89) | Migrate the desktop shell from Tauri to Electron | Done on this Ubuntu machine |

## Partial

| Issue | Ticket | Status |
| --- | --- | --- |
| [#54](https://github.com/musukvl/amba-image-viewer/issues/54) | Populate the OS thumbnail cache and generate thumbnails through OS APIs | Reads OS thumbnails: Electron `nativeImage.createThumbnailFromPath` on macOS/Windows, freedesktop cache on Ubuntu. Does not yet write the shared OS cache. |
| [#70](https://github.com/musukvl/amba-image-viewer/issues/70) | Skip full JPEG reads when a fresh generated thumbnail exists | Fresh generated cache is returned without decoding; embedded lookup still reads the JPEG. |
| [#73](https://github.com/musukvl/amba-image-viewer/issues/73) | Batch thumbnail state updates and virtualize large grids | Thumbnail updates are batched. Grid virtualization is still open. |
| [#79](https://github.com/musukvl/amba-image-viewer/issues/79) | Improve viewer resizing, HiDPI sharpness and oversized images | Resize fit and HiDPI Pixi resolution are in. Oversized-image error handling is still open. |
| [#88](https://github.com/musukvl/amba-image-viewer/issues/88) | Automatically fit the open photo when the viewer is resized | ResizeObserver refits the open photo. |

## Still open

| Issue | Ticket |
| --- | --- |
| [#61](https://github.com/musukvl/amba-image-viewer/issues/61) | Add regression tests for destructive actions and a release smoke test |
| [#67](https://github.com/musukvl/amba-image-viewer/issues/67) | Normalize Windows paths and show all drives in the tree |
| [#72](https://github.com/musukvl/amba-image-viewer/issues/72) | Serve viewer images and thumbnails without base64 data URLs |
| [#74](https://github.com/musukvl/amba-image-viewer/issues/74) | Split App.tsx around an explicit selection model |
| [#85](https://github.com/musukvl/amba-image-viewer/issues/85) | Support case-only renames on Windows and macOS |
| [#86](https://github.com/musukvl/amba-image-viewer/issues/86) | Decide how RAW + JPEG pairs share a sidecar |
| [#87](https://github.com/musukvl/amba-image-viewer/issues/87) | Fix remaining low-priority status, keyboard, rename and map issues |

Issue [#86](https://github.com/musukvl/amba-image-viewer/issues/86) is still a product question. The Lennusadam folder stores sidecars as `DSC01260.xmp` beside `DSC01260.ARW.jpg`, which current pairing does not attach.
