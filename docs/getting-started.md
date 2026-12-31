# Getting started with Amba

[Install Amba](../README.md#installation) for your platform, then open a folder of photos. To upgrade a Homebrew installation, run `brew update` followed by `brew upgrade --cask musukvl/amba/amba`.

## Browse a folder

1. Choose a folder in the tree, or paste a folder or image path into **Path** and press **Enter**. Press **Esc** to discard an edit. Hover over a long path to see it in full.
2. Select **Folders** to see individual files or **Shots** to group [related photos and sidecars](photos.md#photoshots).
3. Double-click an image to open it. Use the arrow keys to browse, **Fit** to see the whole image and **Esc** to return to the gallery. Opening an image by path shows its parent folder in **Path**.

Use **Tiles** to scan previews and **Ctrl** with the mouse wheel to resize them. Switch to **Content** to compare ratings, dates, locations and camera settings. **Filter** combines filename, GPS status and rating. If photos seem to be missing, clear the filters and check **Show hidden** in the tree menu.

Amba displays JPEG, Sony ARW previews, PNG, APNG, WebP, GIF, BMP, AVIF, ICO, CUR and SVG. Animated images appear as stills. You can also open text files, including XMP sidecars and Amba export settings, for a read-only preview.

## Manage files

Use the tree to select files and folders. Hold **Ctrl** (**Cmd** on macOS) to select several items. Select a photoshot to work with its companions or an individual file to work with that file. Check the affected files before confirming a change.

- **Rename** with **F2**. Renaming a photoshot changes the shared name of its members.
- **Copy** and **Paste** to duplicate files. Inside Amba, dragging onto a folder moves the selection. Hold **Ctrl** (**Cmd** on macOS) while dragging to copy instead.
- Drag local files from the tree into Finder, Explorer or GNOME Files to copy them. **Cut** from Amba also works with Explorer and GNOME Files. On macOS, use **Cut** within Amba. If a move involves a shared XMP file, follow the status bar guidance and paste inside Amba.
- When pasting from Explorer, Amba moves only the files you cut. Select any sidecars you want to move with them. Pasting from GNOME Files into Amba copies the files.
- Choose **Open** to launch the default app or **Open with…** to choose another. With VS Code Chat or Codex installed, you can also open a selected folder and files together in a chat draft.

> **Delete permanently** bypasses the Trash or Recycle Bin. Review the list of files, especially when deleting a photoshot or an entire folder.

## Browse other locations

Expand **Network** to find SMB shares or enter an `smb://` address in **Path**. Use **Refresh** after reconnecting. Loading larger previews or scanning for GPS data can read original files over the network.

On Ubuntu, connect Microsoft 365 in **Settings → Online Accounts**, enable Files and open OneDrive in GNOME Files. Refresh Amba and select **OneDrive**. This requires GNOME’s OneDrive support and `gvfs-fuse`.

OneDrive and portable devices are read-only in Amba. Copy photos into a local folder before editing.

## Open from a terminal

Pass a folder or image path to Amba. With no path, Amba restores the last folder. For example, after installing the Debian package, run either command.

```sh
amba-image-viewer ~/Pictures
amba-image-viewer "Photos/holiday 01.jpg"
```

Passing a saved `.amba` profile [renders a JPEG](photos.md#export-a-jpeg) and exits.
