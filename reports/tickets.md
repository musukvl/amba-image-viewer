# Review and performance tickets

Date: 2026-12-24  
Sources: [code-review.md](code-review.md), [performance.md](performance.md)

Amba is usable as a live folder browser, but it is not yet safe on real photos. Six review findings lose files or block the viewer. Performance work can wait behind those fixes. Issue [#54](https://github.com/musukvl/amba-image-viewer/issues/54) was already open for OS thumbnail generation and remains separate.

## P0: must fix before using Amba on real photos

| Issue | Ticket | Review |
| --- | --- | --- |
| [#55](https://github.com/musukvl/amba-image-viewer/issues/55) | Prevent same-folder copy and paste from erasing files | C1 |
| [#56](https://github.com/musukvl/amba-image-viewer/issues/56) | Never let Trash, Cut or Copy target the open folder by accident | C2 |
| [#57](https://github.com/musukvl/amba-image-viewer/issues/57) | Make Replace safe: copy first, then move the old item to Trash | C3, M2 |
| [#58](https://github.com/musukvl/amba-image-viewer/issues/58) | Make the photo viewer work under the production CSP | C4 |
| [#59](https://github.com/musukvl/amba-image-viewer/issues/59) | Fix PixiJS cleanup crash and add an error boundary | C5 |
| [#60](https://github.com/musukvl/amba-image-viewer/issues/60) | Stop the folder watcher reacting to Amba's own reads | C6 |

## P1: must fix for v1

| Issue | Ticket | Review |
| --- | --- | --- |
| [#61](https://github.com/musukvl/amba-image-viewer/issues/61) | Add regression tests for destructive actions and a release smoke test | Section 8 |
| [#62](https://github.com/musukvl/amba-image-viewer/issues/62) | Run backend commands off the main thread, with request sequencing | H1 |
| [#63](https://github.com/musukvl/amba-image-viewer/issues/63) | Keep the grid visible during selection and map clicks | H2 |
| [#64](https://github.com/musukvl/amba-image-viewer/issues/64) | Skip sidecars that are already covered by a selected JPEG | H3 |
| [#65](https://github.com/musukvl/amba-image-viewer/issues/65) | Replace window.confirm with a dialog that lists the items | H5, C2 |
| [#66](https://github.com/musukvl/amba-image-viewer/issues/66) | Enable in-app drag and drop on Windows | H4 |
| [#67](https://github.com/musukvl/amba-image-viewer/issues/67) | Normalize Windows paths and show all drives in the tree | H6 |
| [#68](https://github.com/musukvl/amba-image-viewer/issues/68) | Apply EXIF orientation to thumbnails | H7 |
| [#69](https://github.com/musukvl/amba-image-viewer/issues/69) | Reload thumbnails and the open photo when files change | H8, M1 |

## Performance

| Issue | Ticket |
| --- | --- |
| [#70](https://github.com/musukvl/amba-image-viewer/issues/70) | Skip full JPEG reads when a fresh generated thumbnail exists |
| [#71](https://github.com/musukvl/amba-image-viewer/issues/71) | Read GPS without full metadata for folder maps |
| [#72](https://github.com/musukvl/amba-image-viewer/issues/72) | Serve viewer images and thumbnails without base64 data URLs |
| [#73](https://github.com/musukvl/amba-image-viewer/issues/73) | Batch thumbnail state updates and virtualize large grids |

## P2 and later

| Issue | Ticket | Review |
| --- | --- | --- |
| [#74](https://github.com/musukvl/amba-image-viewer/issues/74) | Split App.tsx around an explicit selection model | Section 5 |
| [#75](https://github.com/musukvl/amba-image-viewer/issues/75) | Remove unused file plugin, asset protocol and unused commands | Section 6 |
| [#76](https://github.com/musukvl/amba-image-viewer/issues/76) | Show tree, watcher and transfer errors in the status bar | Section 7, L1 |
| [#77](https://github.com/musukvl/amba-image-viewer/issues/77) | Decode XMP entities and report damaged sidecars | M4, M5 |
| [#78](https://github.com/musukvl/amba-image-viewer/issues/78) | Fit the map to distant photos and across the 180° line | M7 |
| [#79](https://github.com/musukvl/amba-image-viewer/issues/79) | Improve viewer resizing, HiDPI sharpness and oversized images | M9 |
| [#80](https://github.com/musukvl/amba-image-viewer/issues/80) | Use one sort order for the tree, grid and range selection | M3 |
| [#81](https://github.com/musukvl/amba-image-viewer/issues/81) | Allow only one transfer at a time, and block shortcuts behind dialogs | M10, L13 |
| [#82](https://github.com/musukvl/amba-image-viewer/issues/82) | Preserve dates and symlinks when copying | M11 |
| [#83](https://github.com/musukvl/amba-image-viewer/issues/83) | Use a private, per-user thumbnail cache | M12 |
| [#84](https://github.com/musukvl/amba-image-viewer/issues/84) | Accept only Amba's own items in drag and drop | M14 |
| [#85](https://github.com/musukvl/amba-image-viewer/issues/85) | Support case-only renames on Windows and macOS | M13 |
| [#86](https://github.com/musukvl/amba-image-viewer/issues/86) | Decide how RAW + JPEG pairs share a sidecar | Section 3 |
| [#87](https://github.com/musukvl/amba-image-viewer/issues/87) | Fix remaining low-priority status, keyboard, rename and map issues | P3 |

Fix the P0 tickets before the App.tsx split. Windows and macOS findings still need a check on those platforms.
