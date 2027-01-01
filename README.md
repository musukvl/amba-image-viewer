# Amba Image Viewer

Amba is a cross-platform image-first file manager for macOS, Windows, and Ubuntu. It browses the live filesystem, shows JPEG metadata and maps, and uses XMP sidecars. It does not import photos and does not use a database.

## Image formats

The gallery and viewer support JPEG (`.jpg`, `.jpeg`), PNG, APNG, WebP, GIF, BMP, AVIF, ICO, CUR, SVG and the JPEG extensions `.jfif` and `.jpe`. Extensions are case-insensitive. Use **Previous** and **Next** or the arrow keys to browse a mixed folder. Animated images appear as a still frame. SVG files render as images with external resources disabled.

The additional formats were tested with Electron 39 on Linux. Amba generates their thumbnails with the same decoder as the viewer. They stay separate from Sony ARW and JPEG groups, even with matching filenames. The JPEG metadata, histogram and GPS editing features remain specific to `.jpg`, `.jpeg` and the existing RAW workflow.

## Install

### macOS

This repository doubles as a public Homebrew tap. No GitHub account or token is required.

```bash
brew tap musukvl/amba https://github.com/musukvl/amba-image-viewer.git
brew trust --cask musukvl/amba/amba
brew install --cask musukvl/amba/amba
```

Amba for macOS requires Apple Silicon. Homebrew verifies the SHA-256 digest of the ARM64 DMG. To upgrade, run `brew update` followed by `brew upgrade --cask musukvl/amba/amba`.

### Windows

Download and run `Amba-<version>-win-x64.exe` from the [latest release](https://github.com/musukvl/amba-image-viewer/releases/latest). This is a per-user NSIS installer. Pass `/S` for a silent install.

The workflow does not configure Apple notarization or Windows publisher signing. You may see a platform security warning on first launch or install.

### GNOME

Install the `.deb` from the [latest release](https://github.com/musukvl/amba-image-viewer/releases/latest) on Debian or Ubuntu. In Files, right-click a folder or supported image and choose **Open With → Amba**. The AppImage also includes a desktop entry for use with an AppImage integration tool.

### OneDrive on Ubuntu

In **Settings → Online Accounts**, connect **Microsoft 365** and enable Files. Open the account in **Files**, then refresh Amba’s file tree. Select **OneDrive** or paste a folder address such as `onedrive://user@example.com/OneDrive/Camera%20Roll` into Amba. The same address works on the command line. This requires GNOME’s OneDrive backend and the `gvfs-fuse` package.

Amba uses the current GNOME session. OneDrive is read-only. To save photos locally, copy them in Amba, open a local folder in Amba and paste. Refresh the tree to see remote changes. Large folders can take time to open. Amba requests thumbnails for the visible area and may read original photos when previews are unavailable. **Scan GPS** in the Map header and the GPS and rating filters can read metadata across the folder.

### Open a folder or select a file

On Windows, right-click a folder, drive or the background of an open folder and choose **Open with Amba**. On Windows 11, look under **Show more options**. For supported images and XMP files, choose **Open with → Amba**.

Pass a supported image path on the command line or paste it into **Path** to open the viewer. Amba shows the parent folder in the address bar and selects the file in the tree. Double-click an image in the gallery or tree to open it. While viewing a photo, click another image in the file tree or a marker on the map to display that photo in the viewer. Press **Esc** to return to the gallery. In Tiles or Content view, the same clicks select the photo in place.

Use the buttons at the right of the gallery header to switch from **Tiles** (the default) to **Content**. Each Content row shows a preview, filename, rating, capture date, GPS link and shot settings. **Filter** lets you combine part of a filename, GPS status and an exact rating. Choose **None** for unrated photos. Closing the filter bar keeps filters active. **Clear** or opening another folder resets them.

In **Tiles**, hold **Ctrl** and scroll the mouse wheel to resize previews. Opening another folder restores the default size. Scrolling without Ctrl moves through the folder.

Open **⋯** next to Refresh in the file tree. **Show hidden** (`Ctrl+H`) toggles hidden files and folders in the tree and gallery. Amba remembers your choice between launches. **Collapse all** folds the tree while keeping the current folder or image open.

Expand **Network** to see SMB computers and their shared folders. Opening an `smb://` address expands Network automatically. Use **Refresh** to search for computers again.

Select one photo and scroll down in **Image Info** to search EXIF and XMP by field name, value or source filename. Embedded XMP and sidecar fields appear separately. Expand long values to see their contents. Unknown EXIF tags use numeric IDs, and proprietary maker notes appear as binary data.

Double-click a text file in the tree or press **Enter** to read it in the viewer. Amba highlights XML (`.xmp`, `.xml`), YAML (`.amba`, `.yaml`, `.yml`) and JSON. It also shows plain text in `.txt`, `.log`, `.md` and `.csv` files. Toggle **Wrap lines**, select and copy text, or choose **Open with…** to edit the file externally. Press **Esc** to return to the gallery. The preview reads up to 1 MiB and skips highlighting above 131,072 characters.

Choose **Open in Explorer** (Windows), **Open in Finder** (macOS), or **Open in File Manager** (Linux) from the context menu. Right-click a folder to browse its contents or empty space in the grid to open the current folder. Right-click a file to select it in its containing folder. A tree row targets that exact file, while a thumbnail or the viewer targets the displayed image.

**Copy** and **Cut** take the selected rows and their children, including collapsed children. Paste in Amba or your system file manager.

- In **Shots**, select a photoshot heading to include the entire group. Select a file inside it to leave its siblings in place. For example, selecting `DSC06315.JPG` leaves the RAW and XMP behind.
- A JPEG with nested export settings, such as `DSC06315.crop.jpg`, includes its child `DSC06315.crop.amba` in **Shots**. Selecting the settings alone takes just the settings.
- In **Folders**, file rows have no children. Select both files explicitly to transfer the pair. Switching views after copying or cutting keeps the original selection on the clipboard.

You can also drag a local file, folder or selection from the tree into an open folder in Finder, Windows Explorer or Ubuntu Files (Nautilus). This copies the files and leaves the originals in place. Dragging a photoshot includes its associated files. Within Amba, drop onto a folder to move the selection, or hold **Ctrl** (**Cmd** on macOS) to copy it.

Choose **Cut** (`Ctrl+X`) in Amba and paste with `Ctrl+V` in Amba, Windows Explorer or Ubuntu Files (Nautilus). Files stay in place until you paste. On macOS, **Cut** stays within Amba.

If another photo still needs a shared XMP, the status bar says **within Amba only**. Paste inside Amba to move the photo and copy the shared XMP.

You can also cut files or folders in Explorer and press `Ctrl+V` in Amba. Amba moves exactly what you selected in Explorer. Select the XMP alongside the photo if you want to move both.

**New folder** and **Paste** act on the folder you right-click in the tree. Right-click empty space in the grid to use the current folder. **Paste** appears when the clipboard contains files that can be transferred to that location. **Set position** is available for eligible photos.

Right-click a single file, shot, thumbnail or the displayed image and choose **Open** to use the system default app or **Open with…** to pick another app. The menu shows which file will open. A camera row targets the original RAW when available. A thumbnail or the viewer targets the displayed image, or the original RAW for an embedded preview. To open a specific member, right-click its file row. This works with local files and accessible SMB shares. Copy files from a portable device to disk first. The Ubuntu chooser uses the system Python 3, `python3-gi` and `gir1.2-gtk-3.0`.

To open a chat with a folder and files together, select the files, then **Ctrl-click** (**Cmd-click** on macOS) one folder in the tree. Right-click any selected item and choose **Open in VS Code Chat** or **Open in Codex**. The selected folder becomes the chat workspace. VS Code attaches the selected files, and Codex lists their full paths in an editable draft. You can also select just a folder or just files. Type your question and send it when ready.

These actions require a desktop installation of [VS Code with chat support](https://code.visualstudio.com/docs/configure/command-line#_start-chat-from-the-command-line) (`code` on your PATH on Linux) or the [desktop app that handles Codex links](https://learn.chatgpt.com/docs/app/commands#deep-links).

The command line accepts one folder or file, including relative paths and local `file://` URLs. With no path, Amba restores the last folder. Use `--version` to print the app version and exit.

After installing the Debian package, run

```bash
amba-image-viewer ~/Pictures
amba-image-viewer "Photos/holiday 01.jpg"
amba-image-viewer "Photos/DSC01260.square.amba"
amba-image-viewer --force "Photos/DSC01260.square.amba"
amba-image-viewer --version
```

Passing a version 2 `.amba` file renders the JPEG beside it and exits without opening the gallery. The command prints the output path on success and returns a nonzero exit code on failure. Use `--force` before the path to replace an existing export. Open the file from the tree inside Amba to preview its YAML.

In PowerShell, use the installed executable. Adjust the path if you chose a different install location.

```powershell
$amba = "$env:LOCALAPPDATA\Programs\amba-image-viewer\Amba.exe"
& $amba "$HOME\Pictures"
& $amba ".\Photos\holiday 01.jpg"
& $amba --version | Out-String
```

From a built checkout, use `npm start -- ./Photos` or `npm start -- --version`.

## Edit and export profiles

In a writable folder, right-click an image in the folder grid or file tree and choose **Edit**. You can also use **Edit** in the viewer toolbar. The header shows **Input**, **Profile** and the output JPEG. The settings filename appears next to **Save**.

- Choose a JPEG from the current photoshot in **Input**. The list includes the camera JPEG, processed JPEG and other JPEG renderings, excluding the current output. Switching inputs updates the preview and keeps the profile name. The frame scales with the resolution. A different aspect ratio refits the frame.
- **Profile** is a text field. Keep the default `crop` or enter a name like `square` or `detail.print`. A new name saves the current adjustments as a separate export. Changing the name leaves the previous profile and JPEG untouched.
- To update an existing profile, open its exported JPEG and choose **Edit**. For example, editing `DSC01260.detail.print.jpg` loads `DSC01260.detail.print.amba` and displays the original with the saved frame. You can expand it beyond the previous crop.
- Use letters, numbers, underscores, hyphens and dots in profile names. The `ARW` suffix is reserved for camera files.

Drag the frame to move it or use the eight handles to resize it. Choose **Free**, **Original** or a fixed aspect ratio. The 90° buttons turn the selection with the image. **Straighten** adjusts the horizon in 0.1° steps and keeps the frame inside the photo.

- Changes stay in the editor until you choose **Save**. **Reset** starts over with the full frame. **Cancel** or **Esc** discards the draft and leaves any existing files untouched.
- **Save** writes a YAML recipe and a `.jpg` file next to the source, then opens the result. Both `DSC01260.ARW.jpg` and `DSC01260.ARW.jpeg` export to `DSC01260.crop.amba` and `DSC01260.crop.jpg`. Amba asks before replacing an existing JPEG. Declining keeps the draft open and both files unchanged.
- The JPEG uses the crop’s pixel dimensions at 95% quality, independent of viewer zoom. Transparent areas become white. For RAW without a companion JPEG, export uses the embedded preview.
- **Save**, **Render JPG** and command-line rendering embed capture metadata from **Input** in the exported JPEG. This includes camera and lens details, exposure, capture time, **GPS coordinates** and descriptive fields such as the caption, author, copyright, keywords and rating. Check the location before sharing an export. The JPEG keeps this information when moved without its sidecars.
- A complete GPS pair in the input EXIF takes priority. Embedded XMP, the input’s XMP sidecar and the capture’s XMP or RAW can supply missing data. Named JPEG inputs keep their own metadata. Export normalizes orientation and updates the pixel dimensions. It omits the original thumbnail, proprietary maker notes and other editors’ adjustment instructions. It leaves the source and its XMP untouched.
- Opening the RAW or its companion JPEG always shows the full preview. The original, its XMP and its thumbnail stay unchanged.
- **Save** always renders from the input shown in the header. Keep the source and settings alongside the exported JPEG to resume editing.
- To rebuild a JPEG after updating the source or deleting the export, right-click its `.amba` file and choose **Render JPG**. The input must still match the recorded pixel dimensions. Both the menu and the command line create `.jpg` files and leave the YAML untouched. Amba reads older `.jpeg` recipe keys and updates them on **Save**. If the old `.jpeg` output still exists, move it aside or rename it to `.jpg` before rendering.

The `.amba` file stores export settings in UTF-8 YAML and shares the JPEG’s stem. For example, `DSC06315.square.amba` records how to render `DSC06315.square.jpg` from `DSC06315.ARW.jpg`. Names are relative to the shot so renaming it preserves the link. Include the recipe and source when moving an editable crop. Cropping a named image such as `DSC06315.web.jpg` creates `DSC06315.web.crop.amba` and `DSC06315.web.crop.jpg`.

```yaml
version: 2
recipes:
  square.jpg:
    source: ARW.jpg
    size: [640, 360]
    steps:
      - op: rotate
        degrees: 90
      - op: crop
        aspectRatio: "1:1"
        x: 0
        y: 140
        width: 360
        height: 360
```

`size` records the width and height in pixels after EXIF orientation. Rotation is clockwise about the image center. The crop starts at `(x, y)` relative to the upper left of the rotated image’s bounding box. If the source dimensions change, the editor opens the full frame with a warning. Saving rewrites YAML formatting and comments. Other named recipes are retained. Amba refuses to overwrite a malformed, newer or concurrently edited sidecar.

Amba can read an earlier version 1 recipe from `DSC06315.amba`. Saving writes the new version to `DSC06315.crop.amba` and leaves the old file untouched. If a version 1 `DSC06315.crop.amba` already described a second crop, its definition is retained under `crop.crop.jpg`. Existing JPEGs with that suffix are left alone.

## Photoshots and metadata

Amba groups a Sony RAW file and its companions in the same folder into one **photoshot**. The filename before `.ARW` gives the shot its name, here `DSC06315`.

| File | Role |
| --- | --- |
| `DSC06315.ARW` | Original camera RAW. Metadata edits leave its bytes unchanged. |
| `DSC06315.ARW.jpg` or `DSC06315.ARW.jpeg` | Processed JPEG. Amba uses it for the shot preview when present. |
| `DSC06315.JPG` | Optional camera JPEG. Amba uses it when there is no processed JPEG. |
| `DSC06315.xmp` | The shot's metadata sidecar. Amba creates it on the first edit if needed. |

Extensions are case-insensitive. With neither JPEG present, Amba uses the preview embedded in the RAW. With both present, open the `DSC06315` card for the processed image or the `DSC06315.JPG` card for the camera image. The viewer header shows the displayed filename. Select either JPEG in the file tree to inspect its own embedded EXIF.

Image Info and Content view use each JPEG’s own metadata first. For `DSC06315.JPG` and `DSC06315.ARW.jpg`, missing ratings, GPS coordinates, capture dates and camera settings fall back to `DSC06315.xmp`. Each JPEG can keep a different rating, including an explicit zero. GPS always comes from a single complete coordinate pair. Named edits such as `DSC06315.small.jpg` stay independent. Viewing inherited values leaves the files unchanged.

To rate a JPEG, click the pencil next to **Rate** in Image Info, then click a star to save. Choose **none** to clear the rating or press **Esc** to cancel. Amba writes the rating into that JPEG without recompressing it. Clearing a rating saves zero so a shared XMP rating stays overridden.

In **Shots** view, click a photoshot heading to open its default image and expand or collapse the group. Hold **Ctrl**, **Cmd** or **Shift** while clicking to toggle the group without changing the selection.

In **Shots** view, files such as `DSC06315.md`, `DSC06315.small.jpg` and `DSC06315.edit.web.JPG` appear under `DSC06315` and follow a photoshot rename. Each edited JPEG keeps its own thumbnail and opens independently. These extra files never supply the RAW preview. Copying or cutting the heading includes these files. Select them separately to delete or geotag them.

In **Shots**, expand an exported JPEG such as `DSC06315.square.jpg` to see its settings file, `DSC06315.square.amba`. Open the settings to read the YAML or the JPEG to view the result. Unpaired files stay visible individually. **Folders** always shows the files side by side.

**Set position** on the shot or either companion writes the coordinates to `DSC06315.xmp` and updates EXIF in every matching JPEG. A separate edit like `DSC06315-crop.jpg` remains independent. For a standalone JPEG, Amba writes GPS to EXIF only.

The map centers on the first selected photo with GPS. Otherwise it uses your last pick in this folder, a nearby photo from the folder, or your last pick anywhere. Amba remembers the last map click across restarts, even if you cancel. Only **Save** writes coordinates to files.

If an older `DSC06315.ARW.xmp` exists, Amba reads it until you save a position. Saving migrates it to `DSC06315.xmp`. If both files exist, Amba uses `DSC06315.xmp`, removes an identical duplicate, and keeps any differing legacy file as a `.bak` backup. Browsing alone leaves the files untouched.

Use **F2** or right-click a tree row to rename it. **Rename folder** updates the open path, including when you rename a parent folder. In **Shots** view, **Rename photoshot** on the camera row changes the shared name of all files in that group. Enter just the new name, such as `Sunset`. Each member retains its suffix, including `.ARW.jpg`. **Rename file** on an individual file row changes only that file.

## Data flow

| Layer | Responsibility | Entry points |
| --- | --- | --- |
| TypeScript and React | Navigation, selection, tree focus, keyboard and pointer events, and which resources each pane displays | [App](src/App.tsx), [folder session](src/useFolderSession.ts), [reducer](src/session.ts), [photo resources](src/usePhotoResources.ts), [thumbnails](src/useThumbnails.ts) |
| Electron | Windows, IPC, desktop settings, OS thumbnails and delivery of versioned media URLs | [Main process](electron/main.ts), [settings](electron/settings.ts), [media](electron/media.ts) |
| Rust | Filesystem access and watches, photoshot membership, image processing, metadata, GPS and coordinated file operations | [Commands](backend/src/lib.rs), [folder cache](backend/src/folder_cache.rs), [photoshots](backend/src/photoshot.rs), [metadata](backend/src/metadata.rs), [operations](backend/src/ops.rs) |

1. React requests a folder through Electron. Rust returns physical entries for the tree and grouped cards for the grid. A repeated open checks the current listing before reusing a cached projection.
   The [GPS cache](backend/src/geo_cache.rs) checks file sizes and timestamps from that same listing. It remembers coordinates and confirmed missing GPS for up to 64 recent photo folders in memory. Both maps receive known markers immediately. Background reads fill in missing results and retry failed reads on the next visit.
2. The reducer accepts the latest response together with its selection and filter. A refresh resolves selected paths against the new snapshot. Watch acknowledgments never change selection.
3. Selecting a paired XMP row in the gallery keeps focus on that row and selects the corresponding photoshot. Double-click or Enter on the row opens the XMP text. Opening the gallery card displays the image. A separate rendering has its own card.
4. The inspector follows all member revisions. The viewer, thumbnails and histogram follow the displayed image. For a RAW shot, the map and inspector look for a complete coordinate pair in the sidecar, processed JPEG, camera JPEG and RAW, in that order.
5. **Delete permanently** removes the listed items directly on both local and SMB paths. It bypasses the system Trash and Recycle Bin. Review all photoshot members in the confirmation dialog. Deleting a folder includes its contents. Rust rechecks the list and item types before deletion and requires another review if they change.

Electron reads and writes the last folder and pane widths in `com.amba.imageviewer/ui-state.json` under the platform app data directory. Set `AMBA_CONFIG_DIR` to override the directory containing the file. Rust checks whether the saved folder is available and supplies the home folder as a fallback.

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
- On Linux, Tiles prefers cached system thumbnails at 256, 512 or 1024 pixels. Amba generates missing sizes for local JPEGs. On SMB shares, zooming keeps the small previews on screen while Amba reads visible photos to generate missing larger previews. This can transfer the full JPEG over the network.

## Prerequisites

- [Node.js](https://nodejs.org/) 24.x with npm (tested locally with 24.15.0)
- [Rust](https://rustup.rs/) stable

On Ubuntu, building the backend requires `pkg-config` and `libglib2.0-dev` for GIO. Electron needs the usual desktop libraries such as GTK and NSS. The Chromium sandbox helper may also need:

```bash
sudo chown root node_modules/electron/dist/chrome-sandbox
sudo chmod 4755 node_modules/electron/dist/chrome-sandbox
```

If that helper is not configured, development launches with `--no-sandbox`.

## Development

Install JavaScript dependencies:

```bash
npm ci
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

Packaged files are written to `release/`. Development uses the debug backend, `npm start` uses the release backend and packaged apps use the staged executable in Electron's resources directory.

Run the TypeScript and Rust tests:

```bash
npm test
npm run backend:test
```

Run all [local release checks](docs/local-release.md) with `npm run verify:release`. On Linux install Xvfb and xauth first. Keep the desktop session available for installed-package checks.

Measure backend performance on a folder:

```bash
npm run build
node scripts/perf-backend.mjs /home/musuk/Pictures/2026-12-13-lennusadam
```

The frontend talks to the Rust backend through Electron IPC. There is no import step and no photo database.

## Releases

Run [Release](.github/workflows/release.yml) manually on a branch for a trial build. The workflow uploads the packages as Actions artifacts. It mounts the macOS DMG to verify that both the app and the Rust backend run on ARM64. It also runs the Windows installer silently to verify the installed files.

To publish, update the version in `package.json`, `package-lock.json`, `backend/Cargo.toml` and `backend/Cargo.lock`. Push the release commit to GitHub's default branch, then push a matching `vX.Y.Z` tag to GitHub. The workflow publishes the macOS ARM64 DMG, the Windows x64 installer, the Linux AppImage and the Debian package.

The Homebrew job reads the latest stable GitHub release, generates [Casks/amba.rb](Casks/amba.rb) with the ARM64 DMG link and SHA-256 digest, and verifies the download through Homebrew. It then commits the cask to the default branch using the workflow's `GITHUB_TOKEN`. Allow Actions to write to that branch and pull the bot commit before the next release. To refresh the tap without rebuilding or replacing packages, run [Update Homebrew cask](.github/workflows/homebrew.yml) on the default branch.
