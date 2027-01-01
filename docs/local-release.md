# Local release verification

## Evidence

Keep raw logs, screenshots and hardware notes in a private directory under the ignored `reports/` folder. Each attempt gets its own directory. Keep the first failure alongside any retry. Redact personal names, account identifiers, photo paths and mount addresses before sharing results.

Save a sanitized summary with the release ticket or in a versioned release record. Include the commit SHA, clean or dirty checkout, application version, date, OS and architecture, Node and Rust versions, commands, results, unresolved failures and any missing hardware. For each artifact include the filename, SHA-256 digest, signing or notarization status and whether it was installed, extracted or run directly. A build or a simulated provider alone cannot verify a shipped package or a live account.

## Local checks

Use a clean checkout with Node 24, npm, stable Rust and the [platform prerequisites](../README.md#prerequisites). On Ubuntu install `xvfb` and `xauth`. From the repository root run

```sh
npm ci
npm run verify:release
```

The command records the revision and working tree, runs locked Rust tests (`npm run backend:test`), frontend tests, the production build and GUI regressions. The GUI suite covers startup and opening a JPEG. For just the quick smoke check after a build, run `npm run smoke` (on Linux, `xvfb-run -a npm run smoke`). The build checks TypeScript for both the frontend and Electron. CI skips Rust test debug symbols while keeping debug assertions enabled. It stops at the first failing step. Each run writes a private log under `reports/local-*/`. GUI failures also capture window and Path dimensions and a screenshot when the page is available. Preserve the failing directory when retrying. For watcher allocation failures record OS limits and retry in an environment with available watch capacity. Do not silently skip that test.

The local suite uses disposable data. On Linux it uses private X displays. It excludes optional benchmark and network-share environment overrides. Run the [mounted storage checks](storage-verification.md#adapter-checks) separately. Development Electron tests use a test-only sandbox override. Verify installed applications with their normal launcher and security settings too.

## macOS file clipboard

After `npm run build`, run either test in a disposable macOS desktop session with Xcode Command Line Tools installed. Both replace the system clipboard and clean up their temporary folders. The macOS CI runner uses `npm run test:finder` to cover Finder and AppKit in one Electron session. Set `AMBA_GUI_EXECUTABLE` to an installed Amba executable to check that build.

- `npm run test:pasteboard` uses Command-C and Command-V in Amba and an independent Swift client to read and write file URLs through AppKit. Use this standalone check when Finder automation is unavailable.
- `npm run test:finder` checks the URLs with AppKit, pastes into Finder with Command-V and copies the files back with Command-A and Command-C. It also checks that Amba reads a single JPEG supplied by the Swift client without adding its XMP. Allow the terminal to control Finder and System Events under Automation and to send keystrokes under Accessibility. Leave the desktop focused on the test while it runs.

The tests check two selected images, a paired XMP sidecar, Cyrillic filenames, spaces, `#` and `%`. They verify the original and pasted files byte for byte. Record the Finder result separately from the AppKit check.

## Drag into a desktop folder

After `npm run build`, run `npm run test:drag` on a disposable desktop. The test moves the system pointer and opens Finder, Windows Explorer or Nautilus. Leave the desktop focused on the test. On macOS, allow Finder automation and Accessibility access. The test drags two selected images from the tree and checks the originals and copies, including the paired XMP, byte for byte.

The Windows CI runner uses `npm run test:drag -- --handoff` because its service session cannot open Explorer. This checks the paths and icon passed to Electron. Use the full command on an interactive Windows desktop to verify the drop itself.

On Ubuntu, install `nautilus`, `xdotool`, `xvfb` and `xauth`. Run the test in a separate X session with its own D-Bus session.

```sh
env -u WAYLAND_DISPLAY GDK_BACKEND=x11 dbus-run-session -- xvfb-run -a -s '-screen 0 1800x1000x24' npm run test:drag
```

## Package checklist

Build the candidate from the recorded clean commit with `npm run dist -- --publish never`. Record a SHA-256 digest for each package. Use a disposable machine or profile, and only copies of photos for write tests. Repeat the checklist for each format being shipped.

| Target | Installation checks |
| --- | --- |
| Linux x64 | Run the AppImage directly. Install and launch the deb from the desktop. Check Files integration. |
| Windows x64 | Check installer identity and signature, launch, file associations and exclusive access to a displayed JPEG. |
| macOS ARM64 (Apple Silicon) | Verify architecture, signing and notarization. Install from the DMG. Close all windows, reopen from the Dock and open the position editor twice. |

1. Check clean launch, upgrade from the previous release, restart and restore of the last folder. Verify uninstall or removal without deleting personal photos.
2. Open a file through the OS and navigate via Path and the tree. Check long addresses at minimum width, Ctrl selection, RAW previews, both JPEGs, hidden XMP and F2 targets.
3. Exercise rename collisions and case changes. Copy and move with Skip, Replace and Keep both. Confirm the original bytes and sidecar associations. Review a permanent delete before cancelling and before deleting disposable targets.
4. Force a locked companion, interrupted transfer and insufficient space on disposable storage. Reopen the operation report after navigation and copy the recovery paths. Verify only known failed sources are eligible for retry.
5. Save GPS on a shot, inspect the JPEG and XMP, and retry a failed write. Test offline map recovery. Map tiles come from OpenStreetMap and reveal the viewed area. Opening the Google Maps link sends the selected coordinates to that service.
6. Record real SMB, OneDrive and device results separately. Test reconnect, read-only protections and partial failures. Never count fixture results as hardware acceptance.

To repeat the GUI scenarios against a specific packaged executable, set `AMBA_GUI_EXECUTABLE` to its absolute path and run `xvfb-run -a -s '-screen 0 1600x1000x24' npm run test:gui` on Linux. An extracted package check verifies its payload only. Record any sandbox override separately. Keep the release on hold for unresolved data loss or missing required platform checks.
