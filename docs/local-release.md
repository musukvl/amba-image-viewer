# Local release checklist

Start with a clean checkout of the candidate commit and the [build prerequisites](development.md). Use disposable copies of photos for write tests.

## Run the automated checks

```sh
npm ci
npm run verify:release
```

The local suite runs unit tests, builds Amba and checks startup and GUI workflows. Review the logs under `reports/`. Keep the original failure when retrying a check.

## Check the installed app

[Build the packages](development.md#package-and-publish) and test each format on its target platform. Launch the installed app with its normal security settings.

- **Installation** — Check first launch, upgrades, opening a folder or image from the desktop, restoring the last folder and uninstalling without affecting personal photos.
- **Browsing** — Try long paths, mixed image formats, RAW and JPEG pairs, hidden sidecars and multiple selections.
- **File operations** — Copy, move and rename a photoshot. Check conflicts and interrupted transfers. Review the permanent deletion prompt and cancel before trying it on disposable files.
- **Editing** — Check that ratings and GPS coordinates persist in the expected files. Reopen a crop and verify that exporting it left the source unchanged.
- **Storage** — Check [network shares, OneDrive and portable devices](storage-verification.md) on real connections. Record unavailable hardware separately.

## Check desktop transfers

Use a disposable desktop session. These checks can move the pointer, open windows and replace the clipboard. Keep the desktop focused during each run.

- On macOS, use `npm run test:pasteboard` and `npm run test:finder` with Xcode Command Line Tools installed. Finder automation may require Automation and Accessibility permissions.
- On Windows and macOS, run `npm run test:drag` with Explorer or Finder available.
- On Ubuntu, check [clipboard transfers with GNOME Files](ubuntu-clipboard.md). For drag-and-drop, install Nautilus, xdotool, Xvfb and xauth, then run

```sh
env -u WAYLAND_DISPLAY GDK_BACKEND=x11 dbus-run-session -- xvfb-run -a -s '-screen 0 1800x1000x24' npm run test:drag
```

## Record the result

Record the tested commit, platform, package names and checksums, signing status, results and unresolved issues. Distinguish tests run from source from installed-package checks. Keep raw logs private and remove personal paths and account details from shared reports. Resolve data-loss risks and complete required platform checks before publishing.
