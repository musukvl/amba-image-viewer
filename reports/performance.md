# Amba performance report

Date: 2026-12-24  
Host: Ubuntu 26.04, x86_64  
Build notes: measurements used the Rust backend directly. Debug numbers match `tauri dev`. Release numbers match an optimized desktop build.

## Scope

The v1 spec expects a folder with hundreds of JPEGs to stay usable:

- directory listing returns before thumbnails are ready
- thumbnails load asynchronously
- metadata loads for the current selection, not every file up front
- folder map GPS reads may load after the grid appears

This pass timed the live backend pipeline on generated JPEG folders:

| Fixture | Files | JPEG size |
| --- | ---: | --- |
| `/tmp/amba-perf/small` | 20 | 320×240 |
| `/tmp/amba-perf/hundreds` | 300 | 800×600 |
| `/tmp/amba-perf/thousands` | 1200 | 640×480 |

Each JPEG was a solid-color file written by Pillow. The generated files had no embedded thumbnail and no GPS, so the thumbnail path fell through to tmp generation and `folder_geo_points` still opened every JPEG.

These fixtures are about 8 KB each. The later code review measured realistic 3.7 MiB, 24-megapixel photos and found a folder GPS scan of 100 files taking about 3.0 s, with every backend command still running on the main thread. The listing and cache numbers below remain valid for small files; they understate real camera-folder cost.

## Method

A temporary in-crate probe timed:

1. `list_directory`
2. `read_metadata` for every JPEG
3. `folder_geo_points`
4. `load_thumbnail` first pass, after clearing the tmp cache
5. `load_thumbnail` second pass against the generated cache

The probe ran sequentially. The UI currently loads thumbnails with four concurrent IPC workers, so wall-clock thumbnail time in the app can be lower than the sequential first pass, but the backend still does the same decode work.

## Results

### Debug build

| Operation | 20 JPEGs | 300 JPEGs | 1200 JPEGs |
| --- | ---: | ---: | ---: |
| Directory listing | 0.2 ms | 1.0 ms | 2.0 ms |
| Metadata for every JPEG | 3.5 ms | 47.1 ms | 346.5 ms |
| Folder GPS scan | 3.1 ms | 70.4 ms | 321.7 ms |
| Thumbnail first pass | 497 ms | 16.8 s | 48.0 s |
| Thumbnail cached pass | 0.9 ms | 6.5 ms | 24.9 ms |

### Release build

| Operation | 20 JPEGs | 300 JPEGs | 1200 JPEGs |
| --- | ---: | ---: | ---: |
| Directory listing | 0.1 ms | 0.4 ms | 1.6 ms |
| Metadata for every JPEG | 0.4 ms | 14.6 ms | 135.3 ms |
| Folder GPS scan | 0.4 ms | 14.9 ms | 140.0 ms |
| Thumbnail first pass | 31.7 ms | 765 ms | 2.56 s |
| Thumbnail cached pass | 0.3 ms | 3.6 ms | 13.3 ms |

### Other measurements

- Frontend production bundle: `dist/assets/index-*.js` is about 372 KB before gzip.
- A 800×600 fixture JPEG was 8.2 KB. Real camera JPEGs are much larger, so first-pass thumbnail cost will rise with file size.
- Thumbnail results cross IPC as base64 data URLs. That inflates payload size by about one third and forces the frontend to keep decoded image strings in React state.
- Generated thumbnails are stored under the OS temp directory, which matches the spec.

## What already meets the spec

- Directory listing is cheap even at 1200 small files, so the grid can appear before thumbnails finish.
- Cached thumbnail lookup is cheap.
- The UI already loads thumbnails asynchronously with placeholders and a concurrency limit of 4.
- Metadata for the right panel is requested for the current selection. Folder GPS is a separate call, but that call still runs on the main thread and can freeze the window on real camera folders.

## Bottlenecks

### 1. First-pass thumbnail generation dominates

Release mode needs about 0.8 s of sequential decode work for 300 generated JPEGs and 2.6 s for 1200. Debug mode, which is what `npm run tauri dev` uses, needs 17 s and 48 s. The UI stays interactive because listing is separate, but the grid fills slowly, especially in development.

`load_thumbnail` also reads the full JPEG before looking at the generated cache. Spec order is embedded thumbnail, then OS cache, then generated tmp file, so a full read is required for the first two steps. After a generated thumbnail exists, later visits still re-read the original file.

### 2. Folder map GPS scan reads full metadata

`folder_geo_points` calls `read_metadata` for every JPEG. That path reads the file, EXIF, dimensions, and XMP even though the map only needs path, name, latitude, and longitude. At 1200 files this is 140 ms in release and 322 ms in debug. The spec allows GPS to load after the grid, but the current call still does extra decode work.

### 3. Full-image viewing ships the original JPEG as a data URL

`read_image_data_url` reads the file, decodes it once to validate, then base64-encodes the original bytes for PixiJS. A 20 MB camera JPEG becomes a ~27 MB string in the WebView. Previous/next navigation repeats that cost.

### 4. Thumbnail state updates re-render the whole grid

Each completed thumbnail calls `setThumbnails` with a new object. For hundreds of JPEGs this produces hundreds of React renders of `FolderGrid`. The work is acceptable at 300 items, but it is unnecessary churn.

### 5. No grid virtualization

The folder grid mounts one button and image per JPEG. That is fine for a few hundred items and becomes the next UI limit at thousands, which the spec already describes as progressive loading.

## Improvement recommendations

These are the performance tickets worth opening:

1. **Skip full JPEG reads when a fresh generated thumbnail exists**  
   Priority: high. Keep spec lookup order, but if embedded/OS lookup needs file bytes, still avoid regenerating. After a cache hit on the tmp file, return it without decoding the original again. Also check the generated cache before OS/embedded only if the spec order is preserved; the safe change is to avoid decode/generation when the tmp entry is fresh.

2. **Read GPS without full metadata for folder maps**  
   Priority: high. Add a GPS-only reader used by `folder_geo_points`.

3. **Serve viewer images and thumbnails through the asset protocol**  
   Priority: high. Tauri already enables `assetProtocol`. Returning file URLs instead of base64 data URLs cuts IPC size and WebView memory, especially for previous/next.

4. **Generate thumbnails off the command thread and in parallel**  
   Priority: medium. The frontend already uses four workers, but each `load_thumbnail` command still does CPU decode on the Tauri command path. A small backend pool or `spawn_blocking` keeps IPC responsive.

5. **Batch thumbnail state updates in the grid**  
   Priority: medium. Collect completed thumbnails and flush them on animation frames or in small batches.

6. **Virtualize the thumbnail grid for large folders**  
   Priority: medium. Render only visible cards once folders reach thousands of JPEGs.

7. **Add a GPS fixture to future benches**  
   Priority: low. Current map timings opened files with no coordinates, so they measure scan cost rather than marker payload size.

## Suggested acceptance targets

For a release build on this class of machine:

- list 300 JPEGs in under 10 ms
- finish cached thumbnails for 300 JPEGs in under 50 ms of backend time
- keep first-pass thumbnail generation for 300 camera JPEGs progressive, with the UI interactive throughout
- keep folder GPS scans from decoding image pixels

The current listing and cache numbers already meet the first two targets. First-pass generation and data-URL transfer are the remaining risks.

## Electron Lennusadam pass

Date: 2026-12-24  
Folder: `/home/musuk/Pictures/2026-12-13-lennusadam`  
Shell: Electron, GPU compositing and WebGL enabled after window load  
Backend: release `amba-backend` over JSON-RPC

The folder has 145 entries and 48 camera JPEGs. No photo files were modified.

| Operation | Time |
| --- | ---: |
| Directory listing | 2.3 ms |
| Metadata for all 48 JPEGs | 3273 ms |
| Folder GPS scan | 1.3 ms, 0 points |
| Thumbnail first pass | 135 ms, all `source=os` |
| Thumbnail second pass | 113 ms |
| Open sample JPEG as data URL | 336 ms, 7.7M characters |

The Electron window restored this folder, showed all 48 thumbnails, and opened `DSC01260.ARW.jpg` in the PixiJS viewer. Electron `nativeImage.createThumbnailFromPath` is unavailable on Ubuntu, so this machine used the freedesktop OS cache. macOS and Windows builds will use the Electron thumbnail API.

The remaining transfer cost is still the base64 data URL used for thumbnails and the open photo.
