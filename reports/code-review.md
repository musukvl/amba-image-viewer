# Amba Image Viewer: code review

- **Commit reviewed:** `6983608` (HEAD, after Leaflet was replaced by the vanilla OpenStreetMap map)
- **Date:** 2026-12-24
- **Measured against:** [spec/SPEC.md](../spec/SPEC.md)

## 1. Executive summary

Amba has a sensible shape: small Rust modules, careful sidecar pairing and 39 passing backend tests. **It is not safe to use on real photos yet, and a release build cannot display a photo.**

Six problems are critical. I reproduced all of them by running the project's own code. The IDs refer to section 4.

1. **Copy and paste within one folder erases the file (C1).** The original becomes 0 bytes and the app reports success. Duplicating a folder this way empties every file inside it.
2. **"Move to Trash" can trash the whole folder (C2).** Right-clicking a thumbnail does not select it, so the command acts on the open folder. The confirmation only says "Move 1 item(s) to Trash?".
3. **"Replace" permanently deletes before it copies (C3).** If the copy then fails, both versions can be lost. Moving an inner `Album` folder over its parent `Album` destroys everything in both.
4. **The photo viewer is blank in release builds (C4).** The production security policy blocks PixiJS, and no error is shown.
5. **Closing the viewer can blank the whole window (C5).** In a development build this happens as soon as a photo opens.
6. **On Ubuntu, Amba refreshes itself forever (C6).** Its own file reads trigger its folder watcher, so it keeps re-reading every photo in the open folder.

| Severity | Count | Meaning in this report |
| --- | ---: | --- |
| Critical | 6 | Loses user files, or a core feature does not work |
| High | 8 | A required feature is broken or wrong in normal use |
| Medium | 14 | Wrong or degraded in less common situations |
| Low | 14 | Small defects |

**Where to start:** fix the six critical items before anyone points Amba at photos they care about. C4, C5 and C6 need only small changes. I tried a fix for each outside the repository, and they worked (section 2).

Of the ten v1 acceptance criteria, four are met on Ubuntu, four are partly met and two are not met (section 3).

## 2. Scope and method

**Reviewed:** everything in `src/` and `src-tauri/src/`, plus the Tauri, Cargo, npm, TypeScript and Vite configuration. `node_modules`, `dist` and `src-tauri/target` were excluded.

**How findings were checked.** Each finding carries one of these labels:

| Label | Meaning |
| --- | --- |
| **Reproduced** | I ran the project's code and saw it happen |
| **From code** | It follows directly from the source; I did not run it |
| **Check on Windows/macOS** | Based on dependency source or vendor documentation; I only had Ubuntu |

What I ran:

- **Backend:** the real `folders.rs`, `ops.rs`, `metadata.rs`, `thumbnails.rs` and `state.rs`, compiled in a temporary crate with a small stand-in for `tauri`. I ran the 39 existing tests there, then drove file operations with the same call sequence `App.tsx` uses.
- **Frontend:** the production bundle, served with the exact production CSP and a fake backend that only recorded calls. I used Chromium for all UI checks and repeated the viewer checks in WebKitGTK 2.52.6, the engine Tauri uses on Ubuntu.
- **Live app:** the debug build that was already running, observed from outside without touching it.

**Fixes I tried** (in memory or in the temporary crate only):

| Problem | Change tried | Result |
| --- | --- | --- |
| C4, C5 | Import `pixi.js/unsafe-eval`; only destroy PixiJS once it has started | Photos render under the unchanged CSP, and leaving the viewer works, including in development mode |
| C6 | Watch with `EventKindMask::CORE` | Events caused by Amba's own reads dropped from 6 to 0; real edits were still reported |
| Slow GPS scan | Read only the EXIF block | 0.18 s instead of 3.0 s for the same 100 photos |

**Not covered:** Windows and macOS at runtime, real camera files, the packaged installer, and real Trash operations (I only recorded what would be sent to the Trash).

**About [performance.md](performance.md):** it was written in parallel and reports 15 ms for a GPS scan of 300 photos. Its test files were about 8 KB each. With 3.7 MiB, 24-megapixel files the same function took 3.0 s for 100 photos, so its conclusion that the UI stays interactive should not be relied on.

This review added only this file to the repository. Temporary test files lived outside it and have been deleted.

## 3. Spec compliance findings

### Acceptance criteria (spec section 18)

| # | Criterion | Ubuntu | Reason |
| ---: | --- | --- | --- |
| 1 | Launch and restore the last folder | Met | |
| 2 | Type a path and browse, no import | Met | Windows paths need work (H6) |
| 3 | Folder shows thumbnails and map | Partly | Sideways portrait thumbnails (H7), map fit (M7), endless refresh (C6) |
| 4 | JPEG viewer with fit, zoom, pan, previous/next | **Not met** | Blank in release (C4), crash on leaving (C5) |
| 5 | EXIF, GPS, XMP and file metadata | Partly | XMP text is cut off (M4), empty GPS shown as 0°, 0° (M6) |
| 6 | Thumbnails from embedded data, OS cache or temp files | Partly | OS cache is only read on Linux, with gaps (L11) |
| 7 | File operations, drag and drop, sidecar pairing | **Not met** | C1, C2, C3, H3; also H4 on Windows and H5 on macOS |
| 8 | `.xmp` files stay visible in the tree | Met | |
| 9 | External changes refresh the UI | Partly | The list updates; thumbnails, the open photo and counts do not (H8, L2) |
| 10 | No database or catalog | Met | |

### Other gaps against the spec text

- **5.2, status bar:** "dimensions if known" are never shown (L3).
- **5.3 and 8.1, grid multi-select:** the grid disappears as soon as something in it is selected (H2).
- **8.1, sort order:** the grid and the tree sort names differently (M3).
- **10.2, map:** clicking a point leaves folder view (H2).
- **12.1, Select all:** with a photo open, Ctrl+A also selects folders and `.xmp` files (`src/App.tsx:814`), which then triggers H3.
- **12.2, no permanent delete:** Replace deletes permanently (C3).
- **15.3, permissions:** the web view gets far broader file access than the spec lists (section 6).
- **16, performance:** every backend command blocks the window (H1).

### Spec points to clarify

1. **RAW + JPEG pairs could lose RAW edits.** Lightroom and Camera Raw store RAW edits in `IMG_1.xmp`. Section 9.1 pairs that file with `IMG_1.jpg`, even when `IMG_1.CR2` is in the same folder. Trashing or moving the JPEG therefore takes the RAW file's edits with it. The code follows the spec (`src-tauri/src/folders.rs:187-209`), so this needs a product decision. A safe rule is not to pair `name.xmp` when a non-JPEG file with the same stem exists.
2. **Sections 5.2 and 5.3 conflict.** One replaces the center with a summary when several items are selected; the other requires multi-select inside the grid.
3. **Replace on a folder** should say whether it merges or swaps the folder.
4. **Cmd+H on macOS** is the system shortcut for hiding an app, so it is a poor choice for "Toggle hidden files".

## 4. Correctness bugs

### Critical

#### C1. Pasting into the same folder erases the originals

- **Where:** `src-tauri/src/ops.rs:276-277` and `:321-326`; reached from `src/App.tsx:677` and `:974-988`
- **Status:** Reproduced on Linux. macOS is probably affected too, because Rust documents that `fs::copy` onto the same file is likely to truncate it.
- **What happens:** select a photo, press Ctrl+C, then Ctrl+V. A 5,000-byte file became 0 bytes, and the status said "Copied 1 items". Copying a folder and pasting it into its parent emptied every file inside, including subfolders. A small slip while Ctrl-dragging a thumbnail sends the same request.
- **Why:** the conflict check deliberately ignores a destination that *is* the source, so nothing picks a new name and the file is copied onto itself. JPEGs with a sidecar escape only because the sidecar check does not have that exception.
- **Fix:** when copying, treat "destination is the source" as Keep both, giving `photo (1).jpg`. Also make `copy_one` refuse to copy a file onto itself, as a last safeguard.

#### C2. Trash, Cut and Copy can act on the whole open folder

- **Where:** `src/App.tsx:233` and `:255` (opening a folder selects it), `:930-933` (context menu), `:576-585` (Ctrl-click), `:738-746` (trash)
- **Status:** Reproduced. The trash request contained `/home/u/Photos`, the open folder, in all three cases below.

| Action | Confirmation shown | Actually sent to Trash |
| --- | --- | --- |
| Right-click `bravo.jpg`, choose Move to Trash | "Move 1 item(s) to Trash?" | The whole folder |
| Press Delete with nothing selected | "Move 1 item(s) to Trash?" | The whole folder |
| Ctrl-click `bravo.jpg`, press Delete | "Move 2 item(s) to Trash?" | The whole folder and `bravo.jpg` |

- **Why:** opening a folder puts the folder itself in the selection, and right-click never changes the selection. Rename has a guard for this case (`:758`); Trash, Cut and Copy do not.
- **Fix:** never put the open folder in the selection, select the item under the pointer on right-click, and name the items in the confirmation.

#### C3. Replace permanently deletes first, then copies

- **Where:** `src-tauri/src/ops.rs:301-317` and `:164-173`
- **Status:** Reproduced, three ways:
  - **Nested folder:** moving `Album/Album` up one level and choosing Replace deleted the outer folder, which contained the source. Nothing was left. Archives often unpack into this layout.
  - **Failed copy:** when the source could not be read, the existing destination file was already gone.
  - **Folder over folder:** replacing a `Trip` folder that held two photos with one that held a single new photo left only the new photo.
- **Why:** `remove_existing` uses `remove_file` and `remove_dir_all`, not the Trash, and runs before the copy starts. Spec 12.2 says v1 does not permanently delete files.
- **Fix:** refuse Replace when the source is inside the destination. Otherwise copy to a temporary name first, move the old item to the Trash, then rename the new one into place.

#### C4. The photo viewer is blank in release builds

- **Where:** `src-tauri/tauri.conf.json:23` and `src/components/JpegViewer.tsx:44-58`
- **Status:** Reproduced in Chromium and WebKitGTK.
- **What happens:** the viewer opens with working buttons and a "100%" label but no image. The status bar looks normal.
- **Why:** PixiJS generates code at runtime, which `script-src 'self'` forbids. It rejects with "Current environment does not allow unsafe-eval", and `init()` has no `.catch`. The development CSP allows `unsafe-eval`, so development builds hide the problem.
- **Fix:** add `import "pixi.js/unsafe-eval"` before PixiJS is used, which needs no CSP change, and show an error if `init()` fails. Do not add `unsafe-eval` to the production CSP.

#### C5. Closing the viewer too early blanks the whole window

- **Where:** `src/components/JpegViewer.tsx:59-66`; there is no error boundary in `src/main.tsx:5-9`
- **Status:** Reproduced in Chromium and WebKitGTK:
  - **Release build:** opening a photo and going back to the folder always blanks the window, because C4 stops PixiJS from ever starting.
  - **Release build with only C4 fixed:** leaving the first photo immediately still blanks it (tested in Chromium).
  - **Development build:** opening any photo blanks it. React StrictMode closes and reopens the viewer at once, and `tauri dev` uses the same StrictMode setup.
- **Why:** cleanup calls `app.destroy(true)` even if `init()` has not finished. PixiJS then throws `this._cancelResize is not a function`, and React removes the entire UI.
- **Fix:** in cleanup, destroy only an app that finished starting; the existing `.then` branch already handles the late case. Add an error boundary so one failing pane cannot take down the window.

#### C6. On Ubuntu, Amba triggers its own folder watcher

- **Where:** `src-tauri/src/watch.rs:41-46`; `src/App.tsx:326-351` and `:387-453`
- **Status:** Reproduced in the running app. In 10 seconds with no file changes, it opened each JPEG 60 to 107 times and the folder itself 296 times. Its web process used about 74% of a CPU core.
- **Why:** the default configuration of `notify` 9 reports file *opens* on Linux, and `watch.rs` forwards every event. Each refresh lists the folder and re-reads every JPEG for GPS, which causes more open events and another refresh. The Windows backend does not request these events, and macOS has no equivalent.
- **Impact:** with H1, a folder of real photos should keep the window close to frozen. That is an inference from two separate measurements, not something I timed end to end.
- **Fix:** create the watcher with `EventKindMask::CORE`. Also rescan GPS only when the list of JPEGs or their modified times change.

### High

#### H1. Every backend command runs on the main thread

- **Where:** `src-tauri/src/lib.rs:28-178` (all 23 commands)
- **Status:** From code, with timings measured in a release build on RAM-backed files.
- **What happens:** Tauri runs non-async commands on the main thread, so the window cannot respond until they finish. With 24-megapixel photos, one GPS scan of 100 photos took 3.0 s, one thumbnail 87 ms and opening one photo 69 ms. A large copy blocks the window for its full length, with no progress or cancel.
- **Fix:** use `#[tauri::command(async)]` and run heavy work in `spawn_blocking`. **Add request sequencing in the UI at the same time.** Today commands run one after another, which hides races such as a slow folder overwriting a newer one.

#### H2. The grid cannot hold a selection, and map clicks leave folder view

- **Where:** `src/App.tsx:1000-1039` and `:1080-1089`
- **Status:** Reproduced. The grid is only drawn when no thumbnail is selected:
  - Ctrl-clicking one thumbnail replaces the grid with "2 selected", so a second thumbnail cannot be picked.
  - Clicking a map point shows a card that says "This file is not previewed in v1", for a JPEG.
- **Fix:** draw the grid whenever the center is in folder mode, whatever is selected, and use the summary card only for selections made in the tree.

#### H3. Selecting a photo together with its `.xmp` breaks move and trash

- **Where:** `src-tauri/src/ops.rs:251-253` and `:421-423`; `src/App.tsx:119-132`
- **Status:** Move and copy reproduced; trash from code, because it uses the same pattern.
- **What happens:** the sidecar moves along with its photo, and is then processed again as a separate item that no longer exists. Move shows a false "already exists" dialog, and whichever answer is chosen ends in "Path not found". Every later item is skipped. Copy with Keep both creates a stray `photo.jpg (1).xmp`. The tree lists both files next to each other, so a normal Shift-selection hits this.
- **Fix:** before starting, drop any sidecar whose JPEG is also selected, and any item inside a selected folder.

#### H4. In-app drag and drop does not work on Windows

- **Where:** `src-tauri/tauri.conf.json:13-21`
- **Status:** Check on Windows. Tauri's documentation says HTML5 drag and drop on Windows requires disabling `dragDropEnabled`, which is on by default.
- **Fix:** set `"dragDropEnabled": false` on the window.

#### H5. Move to Trash probably does nothing on macOS

- **Where:** `src/App.tsx:742`
- **Status:** Check on macOS. `wry` 0.58.2 does not implement the WebKit callback behind `window.confirm()`. Apple documents that WebKit then acts as if the user chose Cancel.
- **Fix:** use an in-app or Tauri dialog. That also makes it possible to list the items, as C2 needs.

#### H6. Windows paths break the tree and the address bar

- **Where:** `src-tauri/src/folders.rs:101` and `:106`; `src/App.tsx:192-201`; `src/format.ts:18-25`
- **Status:** Check on Windows.
- **What happens:** `fs::canonicalize` returns paths such as `\\?\C:\Users\me` on Windows. They appear in the address bar and never match the plain home path, so the tree cannot show the current folder. Other drives never appear in the tree either, because its root falls back to the home folder. For `C:\photo.jpg`, `parentPath` returns `C:`, which means "current directory on C:", not the drive root.
- **Fix:** strip the `\\?\` prefix (the `dunce` crate does this) and list drives as tree roots.

#### H7. Portrait photos have sideways thumbnails

- **Where:** `src-tauri/src/thumbnails.rs:60-67`, `:69-98` and `:236-240`
- **Status:** Reproduced for embedded and generated thumbnails with EXIF orientation 6, which phones commonly use for portrait shots. The viewer itself shows these photos upright.
- **Fix:** apply the EXIF orientation when generating a thumbnail, and rotate embedded ones.

#### H8. Changed photos keep showing the old picture

- **Where:** `src/App.tsx:488` (thumbnails) and `:455-480` (viewer)
- **Status:** Reproduced. After a file's modified time changed, neither its thumbnail nor the open photo was reloaded.
- **What happens:** thumbnails are cached by path for the whole session. After an edit, a Replace, or a rename onto a reused name, the grid can show the wrong picture. A thumbnail that fails while a camera import is still copying stays on "Error" until restart.
- **Fix:** key thumbnails and the open image by path, modified time and size, as spec section 11 already does for the disk cache.

### Medium

| ID | Problem | Where | Status |
| --- | --- | --- | --- |
| M1 | **The old photo stays visible while the next one loads.** The selection has already moved on, so Delete acts on a photo the user cannot see. | `src/App.tsx:455-480`, `:846-855` | Reproduced |
| M2 | **Replace keeps the old photo's sidecar.** If the new JPEG has no sidecar, it inherits the old title, rating and keywords. | `src-tauri/src/ops.rs:306-316` | Reproduced |
| M3 | **Shift-select in the tree can pick files outside the visible range.** The tree and the backend sort differently; selecting three rows also selected `photo.jpg` and `zoo.jpg`. | `src/components/FileTree.tsx:108-121`, `src-tauri/src/folders.rs:135-142`, `src/App.tsx:563-574` | Reproduced |
| M4 | **XMP text is cut at special characters.** "Tom &amp; Jerry" became "Tom", "Café" written as `Caf&#233;` became "Caf", and one keyword became two. The parser ignores entity events. | `src-tauri/src/metadata.rs:234-256`, `:269` | Reproduced |
| M5 | **Damaged sidecars are reported as fine.** Plain text, empty and truncated files give no error; only mismatched tags or invalid UTF-8 do. | `src-tauri/src/metadata.rs:195-273` | Reproduced |
| M6 | **Empty GPS data becomes a location.** A `0/0` value is read as 0, so the photo is plotted at 0°, 0°. | `src-tauri/src/metadata.rs:76-82` | Reproduced |
| M7 | **The map can hide every point.** At the default pane width, London + San Francisco and Berlin + Tokyo both showed an empty map. Photos on either side of the 180° line fail too. | `src/map/webMercator.ts:4`, `:86-103` | Reproduced |
| M8 | **The map claims "No GPS" while still scanning.** Every photo is listed as lacking GPS until the scan ends, and the folder's own details wait for it too. | `src/App.tsx:435-436`, `:860-862`, `:1091-1095` | Reproduced |
| M9 | **Viewer rendering gaps.** The image does not adapt when a pane is resized. A 20,000-pixel panorama rendered black with no error. PixiJS runs at 1x resolution, so photos look soft on HiDPI screens. | `src/components/JpegViewer.tsx:45-49`, `:87-100` | Reproduced, except HiDPI (from code) |
| M10 | **Starting a second transfer drops the first.** Shortcuts still work behind the conflict dialog, and a new paste overwrites the unfinished one. | `src/App.tsx:719`, `:802-844` | From code |
| M11 | **Folder copies follow symlinks and lose dates.** Links become full copies, and a link loop fails after creating 40 nested folders. On Linux, copies and moves to another disk reset the modified time to now. | `src-tauri/src/ops.rs:142-162`, `:175-188` | Reproduced |
| M12 | **A second user on the same computer may be locked out.** Without `TMPDIR` (the Ubuntu default), all users share `/tmp/amba-image-viewer`. A second user cannot write there, so startup fails. Thumbnails of private photos are also readable by other users. | `src-tauri/src/state.rs:151-175`, `src-tauri/src/lib.rs:44` | From code |
| M13 | **Changing only the case of a name does nothing on Windows and macOS.** `photo.jpg` to `Photo.jpg` reports success without renaming. | `src-tauri/src/ops.rs:203`, `:217-219` | Check on Windows/macOS |
| M14 | **Any dropped text is treated as a file path.** Dropping the text `/etc/hosts` on the grid requested a move of that file. | `src/App.tsx:974-988`, `src/components/FileTree.tsx:284-294` | Reproduced |

### Low

| ID | Problem | Where | Status |
| --- | --- | --- | --- |
| L1 | The status bar stays red after an error; seven messages never reset it. | `src/App.tsx:291`, `:341`, `:602`, `:787`, `:817`, `:854`, `:1086` | Reproduced |
| L2 | Item counts are not updated after external changes (spec 13). | `src/App.tsx:330-350` | Reproduced |
| L3 | Image dimensions never reach the status bar (spec 5.2). | `src/App.tsx:529-544`, `:602`, `:854` | Reproduced |
| L4 | All shortcuts stop working after clicking "Show hidden", until focus moves away. | `src/App.tsx:805` | Reproduced |
| L5 | Caps Lock disables Ctrl+C, X, V, A and H. | `src/App.tsx:809-823` | From code |
| L6 | Collapsing a parent of the open folder is undone at the next refresh. | `src/components/FileTree.tsx:212-227` | From code |
| L7 | Renaming the open photo clears the selection and closes the viewer. | `src/App.tsx:235-245`, `:775` | From code |
| L8 | Keep both splits dotted folder names: `2024.12.24 Party` becomes `2024.12 (1).24 Party`. | `src-tauri/src/ops.rs:81-104` | Reproduced |
| L9 | Rename keeps stray spaces. `"trip.jpg "` is no longer recognized as a JPEG. | `src-tauri/src/ops.rs:30-41`, `:202` | Reproduced |
| L10 | The map zooms one full level per wheel event, so a trackpad swipe jumps many levels. | `src/map/OsmMap.tsx:142-145` | From code |
| L11 | Linux thumbnail cache: names with parentheses are never found, and outdated thumbnails are accepted. | `src-tauri/src/thumbnails.rs:100-136` | Reproduced |
| L12 | Files with non-UTF-8 names are listed but cannot be opened. | `src-tauri/src/folders.rs:130` | Reproduced |
| L13 | The conflict dialog says "A file named" for folders and has no Cancel. | `src/App.tsx:1207`, `:1216-1229` | From code |
| L14 | Embedded thumbnails are found by scanning for JPEG markers instead of using the EXIF offset, so maker-note data could give a broken preview. | `src-tauri/src/thumbnails.rs:86-93` | From code |

## 5. Architecture and structure issues

### `src/App.tsx` does too much

The file has 1,237 lines, and `App()` alone spans 1,102 (`src/App.tsx:134-1235`), with 24 `useState`, 11 `useRef` and 9 `useEffect` calls. It owns navigation, selection, watching, transfers, thumbnails, metadata, shortcuts, drag and drop, dialogs and layout. No part of it can be tested on its own.

This has already caused bugs. C2 and H2 both come from **spreading the selection across `selected`, `centerMode` and `folderView`**, with the open folder used as a stand-in for "nothing selected". An explicit model removes that ambiguity:

```ts
type Selection =
  | { kind: "none" }                              // folder open, nothing picked
  | { kind: "items"; items: SelectionItem[]; view: "grid" | "viewer" | "summary" };
```

Suggested split, in this order:

| Extract | Takes over | Helps with |
| --- | --- | --- |
| `selection.ts` (plain reducer) | Click, Ctrl, Shift and Select all rules | C2, H2, M3; easy to unit test |
| `useTransfer` + `ConflictDialog` | Copy and move queue, conflicts, results | H3, M10 |
| `useFolder` | Open, refresh, watch, request sequencing | C6, H1, L2 |
| `useThumbnails` | Loading and cache keys | H8 |
| `useStatus` | One function that sets text and type together | L1 |
| `AddressBar`, `StatusBar`, `ContextMenu`, `RenameDialog` | Markup only | Readability |

**Fix the critical bugs first, as small patches with tests, and refactor afterwards.**

### Other structural issues

- **Results are parsed from text.** The UI counts skipped items by searching for "skipped" in a message (`src/App.tsx:696`), and keeps only the last partial failure (`:701-703`). Return counts and a list of failures instead.
- **Rules exist twice and disagree.** There are two `parentPath` functions, and only the one in `FileTree.tsx:47` handles Windows drives, not the one in `format.ts:18`. There are also two sort orders (M3) and two conflict checks (`App.tsx:119-132` and `ops.rs:357-386`).
- **Unused code:** the commands `ping`, `discover_sidecar`, `is_jpeg_path`, `stop_watch` and `prepare_runtime_dirs`, plus `pingBackend` and `isJpegName`.
- **One giant re-render.** Every loaded thumbnail re-renders the whole app and re-filters the "No GPS" list. `performance.md` covers grid batching and virtualization.

## 6. Security and permissions

A file manager needs wide file access, and the Rust commands accepting any path is reasonable. The issue is access the app does not use. Exploiting most of it would first need script injection, which looks unlikely: React escapes all names and metadata, and the CSP blocks inline and remote scripts.

| Priority | Issue | Recommendation |
| --- | --- | --- |
| Should fix | **Unused file plugin with full write access.** `src-tauri/capabilities/default.json:9-52` lets the web view overwrite and permanently delete files under the home folder and mounted drives. No frontend code uses the plugin. | Remove `tauri-plugin-fs`, its npm package and all `fs:` permissions. |
| Should fix | **Unused asset protocol.** `src-tauri/tauri.conf.json:25-52` exposes the home folder, including hidden files. | Turn it off. If images move to it, as `performance.md` suggests, allow only the open folder at runtime. Returning raw bytes from a command avoids it entirely. |
| Should fix | **Dropped text is trusted as a path** (M14). | Use a private drag type such as `application/x-amba-paths`. |
| Should fix | **Shared, readable thumbnail cache** (M12). | Create a per-user folder with owner-only permissions. |
| Optional | **CSP allows unused hosts:** `tile.openstreetmap.fr` and wildcard tile hosts. | Keep only `https://tile.openstreetmap.org` in `img-src`. |
| Optional | **`panic = "abort"`** (`src-tauri/Cargo.toml:40`) turns any panic while parsing an image into a full crash. I found no way to trigger one. | Consider unwinding, since Amba parses untrusted files. |
| Optional | **Map tiles:** OpenStreetMap asks apps to identify themselves; Amba sends a generic browser identity. A test tile loaded fine today. | Make the tile server configurable before wide release. |

## 7. Error handling gaps (spec section 17)

| Required case | Status | Gap |
| --- | --- | --- |
| Path missing or not a folder | Mostly met | The typed text is thrown away, so a typo cannot be corrected (`src/App.tsx:263`). Backspace from a deleted folder fails silently (`:832`). |
| Permission denied | Partly | Expanding a protected folder in the tree shows it as empty, with no message (`src/components/FileTree.tsx:183-194`, `:259-264`). |
| File disappeared during open | Met | |
| JPEG cannot be decoded | Partly | Corrupt files show an error, but a failed PixiJS start (C4) or an oversized image (M9) does not. |
| Sidecar cannot be parsed | Partly | Most damaged sidecars go unnoticed (M5). |
| Map tiles unavailable | Mostly met | Coordinates stay visible, but failed tiles are not retried until the map moves (`src/map/OsmMap.tsx:161-167`). |
| Partial sidecar failure | Mostly met | With several items, only the last failure is shown (`src/App.tsx:701-703`). |

Gaps beyond that list:

- **Watcher errors are never visible.** `refreshFolder` shows the error, then `navigateTo` immediately replaces it with the item count (`src/App.tsx:227-230`, `:257-258`). Reproduced.
- **A transfer that fails midway** does not say how many items were already moved, and does not refresh the view (`src/App.tsx:704-710`).
- **Several failures are swallowed** because promises have no handler: `src/App.tsx:832`, `:873-887`, and `openItem` calls that change folder (`:598`).
- **Startup depends on the temp folder.** If it is not writable, no folder opens at all (`src-tauri/src/lib.rs:44`), although the spec calls that cache disposable.

## 8. Test gaps

**Today:** 39 Rust unit tests, all passing. They cover listing, sidecar discovery, rename, conflicts, metadata and the thumbnail cache well. There are no frontend tests, no tests for `watch.rs` or trash, no CI and no linter, although `App.tsx:307` contains an ESLint directive. `rustfmt` would also change six of the backend files.

The critical bugs sit just outside the tested cases. For example, `copy_folder_into_itself_fails` checks a folder copied *into* itself, but not one pasted *next to* itself, which is C1.

**Add first:**

1. **File operations (Rust):** same-folder copy for a file and a folder; Replace with a nested folder, with an unreadable source and over a non-empty folder; a batch with a JPEG and its sidecar; symlinks.
2. **Destructive UI flows (Vitest and Testing Library, fake backend):** right-click then trash, Delete with nothing selected, Ctrl-click, map click. Assert exactly which paths are sent.
3. **Release smoke test:** load the production bundle with the production CSP, open a photo, leave, and check the window is still there. This alone would have caught C4 and C5.
4. **Watcher:** reading a watched folder must not cause events.
5. **Metadata:** XMP entities, damaged sidecars, `0/0` GPS, EXIF orientation.
6. **Map maths:** far-apart points and points across the 180° line.

Run these in CI on Ubuntu, Windows and macOS, since several findings affect only one platform. The Rust tests should also use unique temp folders; they currently share fixed names under the temp directory, so parallel runs can collide.

## 9. Recommended tickets

### P0: must fix before using Amba on real photos

| Suggested ticket title | Fixes | Rationale |
| --- | --- | --- |
| Prevent same-folder copy and paste from erasing files | C1 | Silent, unrecoverable data loss from a very common action. |
| Never let Trash, Cut or Copy target the open folder by accident | C2 | The most natural way to delete one photo removes the whole folder. |
| Make Replace safe: copy first, then move the old item to Trash | C3, M2 | A failed or nested Replace destroys both versions, against spec 12.2. |
| Make the photo viewer work under the production CSP | C4 | Release builds cannot show photos. A small fix worked in testing. |
| Fix PixiJS cleanup crash and add an error boundary | C5 | One pane can blank the whole app. A small fix worked in testing. |
| Stop the folder watcher reacting to Amba's own reads | C6 | Constant CPU and disk use on Ubuntu. A one-setting fix worked in testing. |

### P1: must fix for v1

| Suggested ticket title | Fixes | Rationale |
| --- | --- | --- |
| Add regression tests for destructive actions and a release smoke test in CI | Section 8 | Keeps the P0 fixes fixed, and catches problems that only appear in release builds. |
| Run backend commands off the main thread, with request sequencing | H1 | Large folders and copies freeze the window. The two changes must land together. |
| Keep the grid visible during selection and map clicks | H2 | Grid multi-select and spec 10.2 do not work today. |
| Skip sidecars that are already covered by a selected JPEG | H3 | Ordinary range selections fail halfway through a move or trash. |
| Replace `window.confirm` with a dialog that lists the items | H5, C2 | Trash probably does nothing on macOS, and the current text hides what will be deleted. |
| Enable in-app drag and drop on Windows | H4 | Required by the spec; one configuration change. |
| Normalize Windows paths and show all drives in the tree | H6 | The tree cannot follow the current folder on Windows. |
| Apply EXIF orientation to thumbnails | H7 | Affects many portrait photos in an image-first app. |
| Reload thumbnails and the open photo when files change | H8, M1 | Showing the wrong picture leads to wrong deletions. |

### P2: should fix

| Suggested ticket title | Fixes | Rationale |
| --- | --- | --- |
| Split `App.tsx` around an explicit selection model | Section 5 | Removes the cause of C2 and H2, and makes the logic testable. |
| Remove the unused file plugin, asset protocol and commands | Section 6 | Cuts access the app never uses. |
| Show tree, watcher and transfer errors in the status bar | Section 7, L1 | Failures currently look like empty folders or success. |
| Decode XMP entities and report damaged sidecars | M4, M5 | Titles and keywords are silently wrong. |
| Read only the EXIF block for folder maps, and ignore empty GPS | M6, M8 | About 17 times faster in testing, and removes false points at 0°, 0°. |
| Fit the map to distant photos and across the 180° line | M7 | Travel folders can show an empty map. |
| Improve viewer resizing, HiDPI sharpness and oversized images | M9 | Core quality for an image viewer. |
| Use one sort order for the tree, grid and range selection | M3 | Range selection can include files the user did not mean to pick. |
| Allow only one transfer at a time, and block shortcuts behind dialogs | M10, L13 | Prevents silently dropped files. |
| Preserve dates and symlinks when copying | M11 | Photographers rely on file dates. |
| Use a private, per-user thumbnail cache | M12 | Fixes startup and privacy on shared computers. |
| Accept only Amba's own items in drag and drop | M14 | Stops stray text from moving files. |
| Support case-only renames on Windows and macOS | M13 | The app reports success without renaming. |
| Decide how RAW + JPEG pairs share a sidecar | Section 3 | Protects RAW edits; needs a product decision first. |

### P3: optional polish

| Suggested ticket title | Fixes | Rationale |
| --- | --- | --- |
| Fix small status bar and keyboard issues | L2, L3, L4, L5 | Cheap fixes that make the app feel reliable. |
| Tidy rename, Keep both and tree behavior | L6, L7, L8, L9 | Small daily annoyances. |
| Improve thumbnail lookup and unusual file names | L11, L12, L14 | Helps some Linux users and imported archives. |
| Smooth map zooming and retry failed tiles | L10, section 7 | Better on trackpads and unreliable networks. |
| Add rustfmt, Clippy and ESLint checks | Section 8 | Clippy found only four style warnings in the five modules I linted, so this is a good time. |

## 10. What is solid and should be left alone

- **Backend module boundaries.** `folders`, `ops`, `metadata`, `thumbnails`, `state` and `watch` each have a clear job. The bugs in `ops.rs` need targeted fixes, not a rewrite.
- **Sidecar pairing.** Discovery order, naming style and platform case rules match the spec and are well tested. Rename, move, copy and Keep both handled JPEG and sidecar pairs correctly.
- **Rename safety.** Existing names are rejected for both the JPEG and its sidecar before anything changes.
- **Saved layout and last folder.** Writes are atomic, sizes are limited, and a damaged file falls back to defaults.
- **Thumbnail pipeline design.** The lookup order and the cache key (path, modified time, size) match the spec. The hand-written MD5 gives correct results.
- **The new map.** Three small files with no dependency, correct projection maths, visible attribution, and coordinates that stay visible when tiles fail. It needs the fit fix (M7), not a return to Leaflet.
- **The strict production CSP.** Keep `script-src 'self'`; the PixiJS module solves C4 without weakening it.
- **Safe text rendering.** File names and metadata are always shown as text, never as HTML.
- **Folder listing.** It is fast, and one unreadable entry does not hide the rest.
- **Spec boundaries.** There is no database, no import step and no metadata writing.
