# Storage verification

Ubuntu 26.04, debug Rust tests. Cold means the first open in a new backend process. The operating system and server caches were left intact. These are individual observations, not throughput guarantees.

| Folder | Entries | First open | Reopen | Directory enumerations |
| --- | ---: | ---: | ---: | ---: |
| Local temporary folder, 1,000 JPEGs plus companions and hidden file | 1,007 visible | 29.9 ms | 17.3 ms | 1 each |
| Mounted GVfs SMB photo folder, read only during test | 196 | 62.1 ms | 20.3 ms | 1 each |

Run `npm run backend:test -- one_enumeration_per_open -- --nocapture` for the generated fixture. For an existing folder run `AMBA_BENCH_FOLDER=/path/to/folder npm run backend:test -- measure_opens -- --ignored --nocapture`. Both calls deliberately revalidate the listing. The projection and member lookups use the native names retained during that enumeration.

## Preview measurements

Run `node_modules/.bin/electron scripts/perf-viewer.mjs --no-sandbox --ozone-platform=x11 /path/to/album` after building, substituting an SMB URL for the remote run. The harness waits for decoded images in the viewport, opens the first card, then waits for the viewer to enable zoom and for another animation frame. Thumbnail times start at renderer navigation. Viewer times start at the double click. Use a folder of viewable photos.

| Ubuntu release run | First thumbnail | 30 visible thumbnails | Viewer frame |
| --- | ---: | ---: | ---: |
| Local | 303 ms | 344 ms | 272 ms |
| Mounted SMB | 583 ms | 6,221 ms | 14,242 ms |
| Local, repeat with GPU vsync and frame limit disabled | 372 ms | 385 ms | 269 ms |
| SMB, same repeat | 431 ms | 1,227 ms | 1,172 ms |

The XWayland driver logged one-second refresh intervals during the slow SMB run. Cache warmth and compositor timing both affect these numbers. They do not measure uncached storage in isolation.

The release backend alternated local and SMB opens 40 times, resolving the first viewer image and loading its thumbnail each time. Linux /proc reported 10 threads (reader plus nine workers) and resident sizes of 8,608, 8,780, 8,856 and 8,872 KiB at ten-open intervals. Watch services can add platform threads. The grid keeps four requests in flight, discards unstarted rows outside overscan and retains at most 512 thumbnail results.

Two more SMB runs with only GPU vsync disabled measured 1,001 ms and 1,087 ms to the viewer frame. The latter used the updated XWayland startup code with no extra performance switches, showing its first thumbnail at 558 ms and all 30 at 1,331 ms. Chromium's frame limiter stays enabled.

## Adapter checks

CI runs `npm run backend:test` and `npm test` on Ubuntu, macOS and Windows. Run `cargo test --manifest-path backend/Cargo.toml storage::tests` for the Rust adapter contracts in isolation. Cross-compiling the tests only verifies compilation.

For manual checks, use a disposable SMB test directory and a portable device with sample photos. Keep originals elsewhere.

1. Mount the share and connect the unlocked device. Refresh Files in Folders and Shots. Check that Home appears first, followed by drives and devices, then network hosts. Expand both trees and switch views. The same branches should remain available.
2. On Windows, visit a local drive, a mapped drive and a UNC share. Check the drive letter remains a drive letter. Navigate up through a share to its server. Check that rename, move and delete are unavailable on root entries. On Unix, repeat with a mounted volume and with two case-distinct subfolders on a case-sensitive share.
3. In the SMB test directory, use sample RAW, processed JPEG, camera JPEG and XMP files. Open both JPEGs, rename the parent, refresh and check focus. Compare the Delete and Set position file lists before cancelling. Hold an exclusive lock on the camera JPEG from another process, save GPS, release the lock and retry. Check the first JPEG and XMP are not rewritten on retry. Inspect the map with watching disabled.
4. While a photo remains displayed, open it exclusively in a second process after the read completes. Replace the disposable photo, refresh and check the new preview. Try a conflicting transfer with Trash unavailable. Verify both originals remain available and inspect any reported recovery paths.
5. On the device, open a JPEG and confirm that write controls, keyboard shortcuts and drag-and-drop cannot change device files. Disconnect while loading, refresh, reconnect and refresh again. Check that a stale device listing does not override the new one. Repeat for the share, including refreshing from Home while the share is disconnected.

The bridge test `viewer_releases_original_for_independent_replace` keeps the backend alive while a second process opens and replaces a viewed JPEG. Windows requests exclusive access and exercises GPS save under that lock. The default fixture is local. Set `AMBA_TEST_SHARE` to a writable test directory on a mounted share or UNC path to exercise the same workflow in a temporary subdirectory there.

### Windows and portable verification on 26 December 2026

Historical evidence for 26 December 2026 is preserved in the [hardware log and open checks](https://github.com/musukvl/amba-image-viewer/blob/50cd4121b9a471182856129032ac06bdd7fb56d4/reports/storage-verification-2026-12-26.md#hardware-log) and [batch measurements](https://github.com/musukvl/amba-image-viewer/blob/50cd4121b9a471182856129032ac06bdd7fb56d4/reports/transfer-benchmark-2026-12-26.md). Keep [current release evidence](local-release.md) separate from those measurements.

The Windows bridge test `hidden_companion_and_locked_camera_retry` also honors `AMBA_TEST_SHARE`. It sets the Windows hidden attribute on a generated XMP, checks both physical target lists and retries a locked JPEG. Use a disposable writable directory that supports the hidden attribute. Run `cargo test --locked --manifest-path backend/Cargo.toml --test bridge` once locally and again for each mounted or UNC path. The temporary directories are created and cleaned up by the tests.
