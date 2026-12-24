# Amba Image Viewer — v1 Specification

## 1. Purpose

Amba is a cross-platform desktop application for macOS, Windows, and Ubuntu. It is an **image-first file manager**, not a photo library.

The live filesystem is the source of truth. Amba does not import photos, does not maintain a catalog, and does not use a database. Photo metadata is read from the operating system, from JPEG EXIF, and from XMP sidecar files that sit next to the images.

v1 opens and inspects JPEG files. Other files remain visible in the file manager, but they are not decoded or previewed.

## 2. Non-goals for v1

The following are out of scope:

- Photo library features: import, albums, collections, faces, ratings workflows, or search catalogs
- Any application database or persistent media index
- Decoding or previewing RAW, HEIC/HEIF, PNG, WebP, GIF, TIFF, or video
- Writing or editing EXIF, GPS, or XMP metadata
- Recursive folder scans in folder view or on the map
- Offline map tiles
- Permanent delete (bypass of the OS trash)
- Cloud sync, sharing, or multi-user collaboration

## 3. Platforms and stack

| Layer | Choice |
| --- | --- |
| Desktop shell | Electron |
| Frontend | React + TypeScript |
| Image viewer | PixiJS |
| Map | Online OpenStreetMap tiles |
| Backend | Rust (filesystem, metadata, thumbnails, trash, watch) |
| UI language | English |
| Spec language | English |

Supported operating systems: macOS, Windows, and Ubuntu.

## 4. Window layout

```mermaid
flowchart TB
  AddressBar[AddressBar]
  subgraph mainRow [MainRow]
    FileTree[FileTree]
    Center[CenterViewerOrThumbs]
    InfoMap[ImageInfoAndMap]
  end
  StatusBar[StatusBar]
  AddressBar --> mainRow
  mainRow --> StatusBar
```

The window has five regions:

1. **Top — address bar.** Editable absolute path of the current folder. Pressing Enter navigates to that path if it exists and is a directory. Invalid paths leave the current folder unchanged and report the error in the status bar.
2. **Left — file tree.** Hierarchical view of folders and files.
3. **Center — viewer or folder grid.** A single JPEG in PixiJS, or JPEG thumbnails when a folder is selected.
4. **Right — image info and map.** Metadata for the current selection, plus a map.
5. **Bottom — status bar.** Short live status: file counts, selected name, and operation results.

Panes are resizable. Pane sizes and the last opened folder are restored on the next launch. If the last folder is missing, Amba opens the user home folder.

## 5. Navigation and selection

### 5.1 Current folder

The current folder is the directory shown in the address bar. It drives:

- which children the center grid can show
- which JPEGs previous/next walks
- which folder Amba watches for external changes

Selecting a folder in the tree sets that folder as the current folder.

Selecting a file sets the current folder to the file’s parent directory.

### 5.2 Selection states

| Selection | Center | Right panel | Status bar |
| --- | --- | --- | --- |
| Folder | Thumbnail grid of direct-child JPEGs | Map of geotagged JPEGs in that folder; folder filesystem metadata | Folder path and counts |
| One JPEG | PixiJS viewer | JPEG EXIF/XMP/GPS, map with that photo if geotagged | File name, dimensions if known |
| One non-JPEG, including `.xmp` | File info, no image preview | Filesystem metadata only | File name and type |
| Multiple items | Summary of the selection, no single-image preview | Count of selected items; map of geotagged JPEGs among the selection | Selected count |

Clicking a JPEG thumbnail in folder view opens that JPEG in the center viewer.

### 5.3 Multi-select

v1 supports multi-select in both the file tree and the thumbnail grid for copy, move, and trash.

- Click: replace selection
- Ctrl/Cmd-click: toggle item
- Shift-click: range select in the current list or grid

A mixed selection of files and folders is allowed. Folder operations apply to the selected folders as filesystem objects. JPEG pairing rules in section 9 still apply to each selected JPEG.

## 6. File tree

The tree shows folders and files, including non-JPEG files and `.xmp` sidecars.

Rules:

- Hidden files and folders are omitted by default. A **Show hidden** toggle reveals them. Hidden means a leading `.` on Unix and the hidden attribute on Windows.
- Sort order is folders first, then files, both by name ascending, using a case-insensitive comparison that remains stable for equal names.
- Expanding a folder loads its children on demand.
- The tree does not hide `.xmp` files. Sidecar pairing is a behavior of file operations, not a visibility rule.
- Selecting a folder switches the center to folder thumbnail view.
- Selecting a JPEG switches the center to the PixiJS viewer.
- Selecting any other file switches the center to file info.

The tree is a file manager tree, not a JPEG-only browser.

## 7. Address bar

- Shows the absolute path of the current folder.
- Is editable.
- Enter navigates to the typed path.
- Navigating to a folder updates the tree selection, center view, right panel, and status bar.
- The last successfully opened folder is remembered across launches.

## 8. Center views

### 8.1 Folder thumbnail grid

When a folder is selected, the center shows thumbnails of JPEG files **directly in that folder**. Nested subfolders are not scanned.

- Non-JPEG files are not shown as thumbnails in the grid. They remain available in the tree.
- Thumbnails use the pipeline in section 11.
- Clicking a thumbnail opens that JPEG.
- The grid uses the same multi-select model as the tree.
- Sort order matches the file tree: name ascending.

If the folder contains no JPEGs, the center shows an empty state.

### 8.2 PixiJS JPEG viewer

When one JPEG is selected, the center shows that image in PixiJS.

Required v1 controls:

- Fit to window on open
- Zoom in and out
- Pan
- Previous and next JPEG in the current folder, in the same name-ascending order as the grid

Previous/next wraps or stops at the ends; v1 stops at the first and last JPEG and disables the unavailable direction.

Rotate, fullscreen, and 1:1 pixel view are out of scope for v1.

### 8.3 Non-image file info

When the selection is a non-JPEG file, including an `.xmp` sidecar, the center shows file info: name, path, size, modified time, and type. It does not attempt to decode the file as an image.

## 9. Sidecar files

Amba reads XMP sidecars. It does not write them in v1.

### 9.1 Discovery

For an image file `photo.jpg`, Amba looks for sidecars in this order:

1. `photo.jpg.xmp` in the same folder
2. `photo.xmp` in the same folder

If both exist, `photo.jpg.xmp` is the paired sidecar. The other file remains a normal visible file.

Sidecar matching is case-insensitive on Windows and case-sensitive on macOS and Ubuntu, following each platform’s filesystem rules. Amba uses the actual on-disk names when pairing.

### 9.2 Pairing during file operations

When the user renames, moves, copies, or trashes a JPEG, Amba treats the JPEG and its paired `.xmp` as one unit:

- **Rename** `photo.jpg` to `trip.jpg` also renames the paired sidecar to the matching new name (`trip.jpg.xmp` or `trip.xmp`, preserving the sidecar naming style already in use).
- **Move** relocates the JPEG and its paired sidecar together.
- **Copy** copies the JPEG and its paired sidecar together.
- **Trash** sends the JPEG and its paired sidecar to the OS trash together.

If the user selects the `.xmp` file itself, the operation applies only to that `.xmp` file.

If a paired sidecar is missing, the JPEG operation proceeds alone.

If a paired sidecar operation fails after the JPEG operation succeeded, Amba reports a partial failure in the status bar and leaves the filesystem as-is for the user to inspect. It does not invent a database repair step.

## 10. Image info and map

### 10.1 Metadata display

All metadata in v1 is read-only.

For a selected JPEG, the right panel shows, when present:

**Filesystem**

- File name
- Absolute path
- Size
- Created time, if the OS provides it
- Modified time
- Paired sidecar path, if any

**Image**

- Pixel width and height
- Color space / bit depth if available from the decoder or EXIF

**EXIF**

- Date/time original
- Camera make and model
- Lens model
- Exposure time, f-number, ISO, focal length
- Orientation
- Software

**GPS**

- Latitude
- Longitude
- Altitude, if present

**XMP** (from the paired sidecar, or from embedded XMP if no sidecar exists)

- Title
- Description
- Rating
- Label
- Keywords

Missing fields are omitted or shown as empty. Amba does not invent values.

For a selected folder, the right panel shows folder filesystem metadata and the folder map.

For a non-JPEG file, the right panel shows filesystem metadata only.

### 10.2 Map

The map uses online OpenStreetMap tiles. Network access is required for tiles.

**Folder selected**

- Plot one point per geotagged JPEG directly in the folder.
- Fit the map to those points when at least one geotagged JPEG exists.
- List JPEGs without GPS separately, off the map.
- Clicking a map point selects that JPEG in the thumbnail grid, updates the status bar, and **stays in folder view**.

**One JPEG selected**

- If the JPEG has GPS, center the map on that point.
- If it has no GPS, show an empty map state and the rest of the metadata.

**No network**

- Keep coordinates and metadata visible.
- Show that map tiles could not be loaded.

## 11. Thumbnails

Folder view must stay responsive. Thumbnail lookup order for each JPEG:

1. Embedded JPEG thumbnail, if present
2. Operating system thumbnail, if available
3. Generate a thumbnail from the JPEG and store it in a temporary folder

On macOS and Windows, Amba reads and generates operating-system thumbnails through Electron `nativeImage.createThumbnailFromPath`. On Ubuntu, Amba reads a valid freedesktop thumbnail cache entry and, on a miss, writes a `large` PNG with `Thumb::URI` and `Thumb::MTime`. If operating-system generation is unavailable, Amba generates a thumbnail itself.

Generated thumbnails live under the OS temp directory, in an Amba-specific cache folder. The cache key is derived from absolute path, modified time, and file size. If any of those change, Amba treats the cache entry as stale.

The tmp cache is disposable. Deleting it must not lose user data. Amba may recreate missing entries on demand.

Thumbnail generation must not block the UI thread. Placeholders are shown until a thumbnail is ready.

## 12. File operations

v1 is a file manager. Supported operations:

- Open / navigate
- Rename
- Copy
- Cut / move
- Paste
- New folder
- Move to trash
- Drag and drop within the app
- Reveal or equivalent path copy is optional; core operations above are required

Operations are available from:

- Context menu
- Keyboard shortcuts
- Drag and drop

### 12.1 Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| Previous / next JPEG | Left / Right |
| Open selected folder or JPEG | Enter |
| Go to parent folder | Backspace or Alt+Up |
| Rename | F2 |
| Copy | Ctrl/Cmd+C |
| Cut | Ctrl/Cmd+X |
| Paste | Ctrl/Cmd+V |
| Select all in current center view | Ctrl/Cmd+A |
| Move to trash | Delete |
| Zoom in / out | `+` / `-` |
| Fit image | `0` |
| Toggle hidden files | Ctrl/Cmd+H |

### 12.2 Trash

Delete moves items to the OS trash or recycle bin after confirmation. v1 does not permanently delete files.

JPEG trash also trashes the paired sidecar, as specified in section 9.2.

### 12.3 Name conflicts

If copy or move would overwrite an existing file or folder, Amba asks the user to:

- **Replace**
- **Skip**
- **Keep both** (destination name gets a numeric suffix)

The dialog applies per conflict, with an option to apply the same choice to remaining conflicts in that operation.

Rename onto an existing name is rejected with a status-bar error. It does not silently overwrite.

### 12.4 Drag and drop

- Dropping onto a folder moves items by default.
- Ctrl/Cmd-drop copies.
- Dropping a JPEG also moves or copies its paired sidecar.
- Invalid drops, such as dropping a folder into itself, are rejected.

### 12.5 New folder

New folder creates an untitled directory in the current folder and starts rename. Name conflicts follow the rename rule: reject and report.

## 13. Filesystem watching

Amba watches the current folder.

If another program adds, removes, renames, or modifies files in that folder, Amba refreshes:

- file tree children of the current folder
- thumbnail grid, if folder view is active
- metadata and map for the current selection
- status bar counts

If the currently selected file disappears, Amba clears the selection and stays in the current folder.

Watch errors are reported in the status bar. The user can still navigate and reload by leaving and re-entering the folder.

v1 watches the current folder only, not the entire tree.

## 14. Status bar

The status bar shows short, current information, for example:

- `128 items, 42 JPEGs` when a folder is selected
- `photo.jpg` when a file is selected
- `3 selected`
- operation results: `Moved 2 items to Trash`
- errors: `Path not found`, `Rename failed: name already exists`

The status bar is not a log viewer. It shows the latest relevant state or result.

## 15. Architecture

```mermaid
flowchart LR
  UI[ReactUI]
  Pixi[PixiJSViewer]
  Map[OsmMap]
  IPC[ElectronIPC]
  FS[Filesystem]
  Meta[MetadataReaders]
  Thumb[ThumbnailPipeline]
  Watch[FolderWatch]
  Trash[OsTrash]
  UI --> Pixi
  UI --> Map
  UI --> IPC
  IPC --> FS
  IPC --> Meta
  IPC --> Thumb
  IPC --> Watch
  IPC --> Trash
```

### 15.1 Rust backend

The Electron main process starts a Rust backend and owns:

- Directory listing and file tree data
- Path validation and navigation
- Rename, copy, move, new folder, trash
- Sidecar discovery and paired operations
- EXIF, GPS, and XMP reads
- Thumbnail extraction and tmp generation
- Current-folder watching
- Last-folder and layout persistence in the OS app-config location

Persistence of window layout and last folder is application state, not a photo catalog. It must not store image libraries, tags, or imported media records.

### 15.2 React frontend

The frontend owns:

- Window layout
- File tree, address bar, status bar
- Thumbnail grid
- PixiJS viewer
- Metadata panel
- Map rendering
- Selection, keyboard, context menus, and drag-and-drop

The frontend never talks to a database. It requests live filesystem and metadata results from the backend.

### 15.3 Permissions

Amba needs:

- Read access to user-selected folders and files
- Write access for rename, copy, move, new folder, and trash
- Network access for OpenStreetMap tiles
- Write access to the OS temp directory for generated thumbnails
- Write access to the OS app-config directory for last folder and pane sizes

## 16. Performance expectations

v1 should remain usable for a folder with hundreds of JPEGs:

- Directory listing returns before all thumbnails are ready
- Thumbnails load asynchronously
- Metadata for the right panel loads for the current selection, not for every file up front
- Folder map GPS reads may load after the grid appears

A folder with thousands of JPEGs may load thumbnails progressively. The UI must stay interactive.

## 17. Error handling

Amba reports errors in the status bar and, for destructive or conflicting operations, in a dialog.

Required cases:

- Path does not exist or is not a directory
- Permission denied
- File disappeared during open
- JPEG cannot be decoded
- Sidecar exists but cannot be parsed: show filesystem and EXIF data, and report that XMP could not be read
- Map tiles unavailable
- Partial sidecar pairing failure during a file operation

Corrupt JPEGs stay listed. Opening one shows an error in the center instead of a blank viewer.

## 18. Acceptance criteria for v1

v1 is complete when all of the following are true on macOS, Windows, and Ubuntu:

1. The app launches and restores the last folder, or home if that folder is gone.
2. The user can type a folder path and browse the live filesystem with no import step.
3. Selecting a folder shows direct-child JPEG thumbnails and a map of geotagged JPEGs in that folder.
4. Selecting a JPEG shows the PixiJS viewer with fit, zoom, pan, and previous/next.
5. The right panel shows available EXIF, GPS, XMP, and filesystem metadata, read-only.
6. JPEG thumbnails resolve from embedded data, OS cache, or generated tmp files.
7. Rename, copy, move, new folder, drag-and-drop, and trash work, with JPEG+sidecar pairing.
8. `.xmp` files remain visible in the tree.
9. External changes in the current folder refresh the UI.
10. No photo database or import catalog is created.

## 19. Later versions

Possible later work, explicitly not part of v1:

- PNG, WebP, TIFF, HEIC, and RAW
- Metadata editing written to XMP sidecars
- Recursive folder view
- Offline maps
- Rotate, fullscreen, and 1:1 viewer modes
- User-selectable sort
