# Working with photos

## Photoshots

A photoshot groups related files in the same folder. For example, **Shots** can show these files under a single camera name, `DSC06315`.

| File | Purpose |
| --- | --- |
| `DSC06315.ARW` | Sony RAW original |
| `DSC06315.JPG` | Camera JPEG |
| `DSC06315.ARW.jpg` | Processed JPEG |
| `DSC06315.xmp` | Shared metadata stored alongside the images |

Amba previews the processed JPEG when available, then the camera JPEG, then the preview embedded in the RAW. Expand the shot to choose a specific file. Named edits such as `DSC06315.square.jpg` open independently.

When moving a photo, check which companions are included. Keep the source, export and settings together if you want to edit the export later.

## Inspect and rate a photo

Select a photo and open **Image Info**. Search EXIF and XMP by field name, value or source file. Each JPEG can have its own metadata and inherit missing values from the shared XMP.

To rate a writable JPEG, click the pencil beside **Rate** and choose a star. Choose **none** to clear the rating, even if the shared XMP contains one. Amba saves the rating in the JPEG without recompressing the image.

## Set a location

Choose **Set position**, pick a location and review the affected files before saving. For a photoshot, Amba updates the shared XMP and matching JPEGs. The RAW file stays unchanged. For a standalone JPEG, Amba writes the location directly to the file.

The map requests tiles from OpenStreetMap for the area in view. Opening a Google Maps link sends the selected coordinates to Google.

## Export a JPEG

1. Open a photo in a writable folder and choose **Edit**. Select the source under **Input**.
2. Crop, rotate or straighten the image. Give the **Profile** a name, such as `square`.
3. Choose **Save**. Amba writes a JPEG and a matching `.amba` settings file beside the source. The original image stays unchanged.

Open the exported JPEG and choose **Edit** to adjust the crop from the original. Use a different profile name to keep both versions. If the source dimensions change, review the crop before saving again.

> **Before sharing an export**, check its metadata. The JPEG can include GPS coordinates, captions, author information and ratings even when shared without any sidecars.

To rebuild the JPEG, right-click its settings file and choose **Render JPG**. You can also pass the settings file to Amba from a terminal. For example, on a Debian installation, run

```sh
amba-image-viewer "Photos/DSC06315.square.amba"
```

The command prints the output path on success. Use `--force` before the path only when you intend to replace an existing export.

See [Managing files](getting-started.md#manage-files) for copying, moving and renaming photoshots.
