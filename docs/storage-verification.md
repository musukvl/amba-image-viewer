# Check storage and recovery

Use a disposable photo folder containing a RAW file, its companion JPEGs and an XMP sidecar. Keep a separate copy for comparison. Record which locations you tested as part of the [release checklist](local-release.md).

## Local folders and SMB shares

- Navigate by path and through the tree. Open the same photo in **Folders** and **Shots** and confirm the preview and metadata agree.
- Rename the parent folder and check that the current path and selection follow it. Change a file outside Amba, refresh and check the new preview.
- Copy and move the photoshot. Test a name conflict and verify that the expected files and sidecars arrive intact.
- Interrupt a transfer or make a companion temporarily unwritable. Review the error and recovery options, retry and check for missing or duplicate files.

## OneDrive and portable devices

Connect a real account or unlocked device using the [location guide](getting-started.md#browse-other-locations). Open an image and copy it to a local folder. Verify that the copy matches the original and that editing, moving and deleting cannot change the remote files.

## Disconnect and reconnect

Disconnect a share or device while a folder is loading. Check that you can still browse local folders. Reconnect, refresh and reopen the remote folder. Confirm that the listing and selection refer to the current location.
