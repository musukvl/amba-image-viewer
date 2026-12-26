# Storage and photo operations · verification on 26 December 2026

**Branch only.** [The tested code at cb2933f](https://github.com/musukvl/amba-image-viewer/tree/cb2933f4697d8ec7410dde1f09b882e9f28840ca) includes [the rename fix at 374d81b](https://github.com/musukvl/amba-image-viewer/commit/374d81b345f1fb7e5a2ca2455db45d623a781b43). It was 18 commits ahead of [main at 16fd64f](https://github.com/musukvl/amba-image-viewer/tree/16fd64feb1a5a41e465ffc40277d3f014eb40145). Neither fix was in the released v0.7.0 build. [CI passed on Windows, Ubuntu and macOS](https://github.com/musukvl/amba-image-viewer/actions/runs/51929388987). The remaining release checks require a GVfs mount on Ubuntu and a mounted share on macOS.

The [original architecture review](architecture-review-v0.7.0.md) describes the earlier revision. [Transfer measurements](transfer-benchmark-2026-12-26.md) include the 1,000-file cutoff and raw samples.

## Findings and changes

| Finding | What changed | Evidence |
| --- | --- | --- |
| A · Rename mode | Capture the actual preview before the context menu changes selection. Rebase that path after a rename, preserving grid or viewer mode. | [Session tests](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/src/session.test.ts#L64-L103) and Windows Electron checks below |
| B · A stale Replace decision | Review each physical source, existing or absent target and old companion. Rebuild the batch from authorized inputs. Reject a changed review before writes and offer a new review with all prior decisions cleared. | [Batch preflight](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/ops/transfer.rs), [destination and companion tests](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/ops.rs#L766-L884), [controller tests](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/src/transferController.test.ts) |
| C · Cross-volume cleanup | Prefer a rename that cannot overwrite a late arrival. For a copied move, compare source revisions and file bytes, check both paths again, then remove only verified entries and empty directories. Expose both paths when cleanup is uncertain. | [Move guard](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/ops/move_guard.rs), [fault injection](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/ops.rs#L912-L965), [rollback and delete confirmation](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/ops.rs#L1012-L1059) |
| D · Hidden sidecars | Include hidden XMP in physical reviews and preserve the Windows hidden attribute through GPS replacement. | [Bridge tests](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/tests/bridge.rs), [GPS writer](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/gps_write.rs) |

```mermaid
flowchart TD
    A["Select files or shots"] --> B["List each source parent and the destination"]
    B --> C["Review members, target revisions and absences"]
    C --> D["Collect conflict choices in the renderer"]
    D -->|Cancel| E["No writes"]
    D --> F["Rebuild the batch in Rust"]
    F -->|Changed| G["Discard choices and ask for fresh review"]
    G -->|Review again| B
    G -->|Cancel| E
    F -->|Matches| H["Validate each member before use"]
    H --> I["Publish or return a per-file error"]
    I -->|Copied move| J["Verify contents and revisions"]
    J -->|Uncertain| K["Retain source and report recovery paths"]
    J -->|Verified| L["Remove verified files and empty folders"]
```

**Recovery limits.** A batch can partly succeed. A process killed during a copy cannot send a final result, so check both locations before retrying. No persistent restart journal was added. Revision checks use filesystem identity or creation time, file type, modification time and length. They can miss edits that preserve all observed metadata. Byte verification adds I/O for copied moves. Concurrent external writes cannot be made transactional across filesystems.

## Hardware log

The Windows checks used disposable fixtures on a local disk, a mapped SMB share and its UNC alias. The app ran with isolated settings. No existing photo was used as a mutation target. All recorded Windows results apply to the code in cb2933f. The first Pixel and rename exercises used development builds of the relevant fixes before the final commit.

| Platform and access | Result | Observation |
| --- | --- | --- |
| Windows · local | Passed | 130 Rust unit tests and three bridge tests passed. One opt-in folder measurement was ignored. All 74 frontend tests passed. Release build and Electron smoke passed. |
| Windows · mapped drive and UNC | Passed | Each alias listed the same fixture. Drive syntax was retained. Protected drive, server and share roots rejected delete and transfer reviews. A temporary second mapping disappeared from roots after disconnect. Refresh from Home and remapping displayed only the renamed file. The original mapping stayed connected. |
| Windows · mapped drive, Electron | Passed | Renamed a shot, current folder and ancestor through F2 and context menus. Grid stayed open when used initially. The viewer retained the processed JPEG and later the camera alternate. The address and watch followed the renamed folder. A single JPEG rename left the RAW, processed JPEG, XMP and unrelated file intact. |
| Windows · mapped and UNC, Electron and bridge | Passed | An independent process exclusively opened all four members with a JPEG displayed and replaced the displayed JPEG and XMP. After a delayed read, saving waited for the handle to close. Repeated concurrent read and GPS requests succeeded. An independent SMB replacement changed reported width from 32 to 120 pixels. |
| Windows · local, mapped and UNC, bridge | Passed | For a RAW with two JPEGs and a hidden XMP, Delete reviewed four paths and GPS reviewed both JPEGs and XMP. Locking the camera JPEG produced one failed outcome. Retry touched only that JPEG. XMP stayed hidden. XMP and the first JPEG retained their bytes and modification times on retry. |
| Windows · mapped drive, Electron | Passed | With watch registration disabled in the harness, a real GPS write followed by the editor completion event triggered another GPS scan. The map marker remained visible and the viewer stayed open. |
| Windows · local ↔ SMB | Passed | A folder round trip preserved bytes. Editing a target after review blocked Replace. With share Trash unavailable, a conflicting move restored both originals. An edit and late new file during another move survived, with both recovery paths returned. |
| Windows · interrupted move to SMB | Partial copy recovered manually | Stopped only the disposable backend after the first destination appeared. All 36 sources remained intact and one destination existed. Inspected both sides and removed the fixtures. This exercises process termination separately from the injected copy failure. |
| Windows · Pixel 10 Pro, USB file transfer | Passed after unlock | Initial Shell re-parsing failed on internal storage. [The fix](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/portable.rs) retains Shell item IDs. Verified the generated 32 × 16 JPEG byte for byte, metadata and thumbnail. Write capabilities were disabled and delete, GPS and transfer reviews were rejected. After unplugging, stale access failed. On reconnect the phone initially exposed zero folders. After USB storage was available, refresh and a fresh backend read succeeded. Removed the generated sample and verified its absence. |
| Ubuntu 26.04 under WSL | Local tests only | Ran Linux unit tests under WSL and native Ubuntu CI. No GVfs SMB mount was available. Prior [folder timings](../docs/storage-verification.md) refer to a different run. |
| macOS | CI only | Native macOS tests passed. No mounted test share was available. |

**Still unverified on hardware.** Repeat the [storage checklist](../docs/storage-verification.md#adapter-checks) on Ubuntu GVfs and macOS. Check case-distinct subfolders, root ordering and expanded tree state across both modes, device shortcuts and drop handling, and disconnect during an active device read. The Pixel check disconnected after a completed read. The Windows mapping check exercised loss of the alias while the server remained online. It does not simulate a server outage.

## Issue reconciliation

| Issue | Branch evidence | Remaining work |
| --- | --- | --- |
| [#101 · Directory index](https://github.com/musukvl/amba-image-viewer/issues/101) | [Enumeration tests](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/folder_cache.rs), [batch listing test](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/ops.rs#L886-L910) and [transfer counts](transfer-benchmark-2026-12-26.md) | Repeat mounted-share checks on Unix, including hidden and case-distinct files. |
| [#102 · Selection and previews](https://github.com/musukvl/amba-image-viewer/issues/102) | [Selection tests](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/src/selection.test.ts), [rename cases](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/src/session.test.ts#L64-L103) and physical target checks above | Check the same interactions across both tree modes on Unix mounts. |
| [#103 · Recovery](https://github.com/musukvl/amba-image-viewer/issues/103) | [GPS and viewer bridge](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/tests/bridge.rs), [move guard](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/ops/move_guard.rs) and [conflict decisions](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/src/transferController.test.ts) | Check server loss during a write on other providers. A killed process may leave a partial destination. |
| [#104 · Preview scheduling](https://github.com/musukvl/amba-image-viewer/issues/104) | [Queue](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/src/thumbnailQueue.test.ts), [reader tests](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/src/viewerReads.test.ts), [previous frame measurements](../docs/storage-verification.md#preview-measurements) and real exclusive access above | Measure queue saturation, rapid scrolling and full desktop memory on representative shares. |
| [#105 · Controller boundaries](https://github.com/musukvl/amba-image-viewer/issues/105) | [Transfer controller](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/src/transferController.ts), [planning](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/ops/transfer.rs), [typed bridge](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/tests/bridge.rs) and three-platform CI | Continue separating pure decisions from filesystem execution. The planner still needs real directory observations. |
| [#106 · Storage model](https://github.com/musukvl/amba-image-viewer/issues/106) | [Storage tests](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/src/storage.test.ts), [backend checks](https://github.com/musukvl/amba-image-viewer/blob/cb2933f4697d8ec7410dde1f09b882e9f28840ca/backend/src/storage.rs) and Windows reconnects above | Complete the GVfs and macOS hardware rows. Portable access remains read-only. |
