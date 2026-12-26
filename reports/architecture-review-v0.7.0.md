# Amba architecture review · progress since v0.7.0

**Follow-up on 26 December 2026.** [The verification report](storage-verification-2026-12-26.md) records the rename and transfer fixes, Windows SMB and Pixel checks, and [passing CI](https://github.com/musukvl/amba-image-viewer/actions/runs/51929388987) at `cb2933f`. [The batch benchmark](transfer-benchmark-2026-12-26.md) compares the original and updated planners. The fixes are on `codex/storage-and-photo-operations`. The outstanding hardware work is on Ubuntu GVfs and macOS.

## Review snapshot before the fixes

**26 December 2026** · [Reviewed branch at edd0e7f](https://github.com/musukvl/amba-image-viewer/tree/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1) · [Compare with main at 16fd64f](https://github.com/musukvl/amba-image-viewer/compare/16fd64f...edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1) · [CI results](https://github.com/musukvl/amba-image-viewer/actions/runs/51915670697)

**The six refactors are substantially implemented on `codex/storage-and-photo-operations`.** The branch contains 16 commits beyond `main`. At review time GitHub still showed all six issues open, and `main` still pointed to the Homebrew update after [v0.7.0](https://github.com/musukvl/amba-image-viewer/releases/tag/v0.7.0). Both builds identify themselves as 0.7.0. Use the commit ID when comparing behavior.

**My recommendation is to stabilize this branch before starting another structural refactor.** Fix the viewer regression after rename, protect destination changes while a Replace dialog is open, and test the copy-and-delete fallback used for cross-volume moves. The biggest remaining performance opportunity is to plan transfers in batches. The earlier recommendation to eliminate repeated scans while building a folder view has already been implemented.

[Ticket status](#1-ticket-status) · [Current architecture](#2-current-architecture) · [Correctness findings](#3-correctness-findings) · [Performance](#4-performance) · [Suggested changes](#5-suggested-changes) · [Verification](#6-verification)

## 1. Ticket status

The assessments below describe the reviewed branch. GitHub issue state is independent of the code assessment. No tickets were changed.

| Ticket | What changed | What remains |
|---|---|---|
| [#101 · Directory index](https://github.com/musukvl/amba-image-viewer/issues/101) | **Core work verified.** [Native name and stem indexes](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/photoshot.rs#L73-L164) support sidecar matching and card projection from one listing. [Tests](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/folder_cache.rs#L305-L366) cover enumeration count, companion precedence and native identity. | Check hidden companions on Windows. Track directory enumeration separately during batch operations. |
| [#102 · Files, shots and previews](https://github.com/musukvl/amba-image-viewer/issues/102) | **Implemented with a regression.** [PhysicalEntry, Photoshot and PreviewCard](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/types.ts#L25-L62) distinguish the source from its card. [Session logic](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/session.ts#L17-L57) keeps independent JPEG cards and supports physical row focus. | Restore the previous viewer mode on rename. Exercise the complete command path from both tree modes and the viewer. |
| [#103 · Partial writes and recovery](https://github.com/musukvl/amba-image-viewer/issues/103) | **Substantial implementation.** [Per-file outcomes](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/outcome.rs) carry errors and recovery paths. [GPS retry](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/gps_write.rs#L269-L339) checks reviewed revisions. [Replacement](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/ops.rs#L249-L328) stages the incoming file and can restore the old one. Transfer totals survive a rejected command. | Bind Replace to the reviewed destination. Verify the cross-volume move fallback and report both copies if cleanup fails. Test interrupted SMB operations. |
| [#104 · Responsive browsing](https://github.com/musukvl/amba-image-viewer/issues/104) | **Implemented and measured in part.** [Visible rows](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/components/FolderGrid.tsx#L77-L100) drive a [four-request queue](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/thumbnailQueue.ts). [Bounded Rust workers](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/workers.rs) replace thread-per-request dispatch. [RAW previews](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/photoshot.rs#L382-L410) share generation and publish complete files. | Measure fast scrolling, queue saturation and full application memory on representative shares. Confirm external replacement with the actual viewer open. |
| [#105 · Feature boundaries](https://github.com/musukvl/amba-image-viewer/issues/105) | **Major extraction complete.** File actions, transfer decisions, locations, map scanning and pane layout moved out of App. Rust now has [operation planning](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/operation_plan.rs), [GPS encoding](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/gps_codec.rs), [metadata parsing](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/metadata_codec.rs) and [bridge tests](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/tests/bridge.rs#L52-L109). | Test how controllers compose, starting with rename. Separate transfer planning from execution where batching requires it. |
| [#106 · Storage model](https://github.com/musukvl/amba-image-viewer/issues/106) | **Core model implemented.** [Rust addresses and descriptors](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/storage.rs#L129-L305) model local, mounted, SMB and portable locations. [Backend checks](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/storage.rs#L313-L382) cover submitted and resolved locations, including implicit replacement targets. | Run and record the real-device disconnect and reconnect checks. Compare capability hints for unopened branches and clipboard paths with backend decisions. |

### What changed in the codebase

| File | v0.7.0 | Reviewed branch | Interpretation |
|---|---:|---:|---|
| `src/App.tsx` | 1,144 lines | 655 | The component now delegates several complete workflows. |
| `src/components/FileTree.tsx` | 593 | 523 | Expansion, refresh and rendering remain coupled. |
| `backend/src/metadata.rs` | 1,351 | 1,049 | Parsing moved out. Resource selection and fallback reads remain. |
| `backend/src/ops.rs` | 1,466 | 1,589 | Recovery and tests grew. The production transfer loop is the useful boundary to extract next. |
| `backend/src/storage.rs` | 54 | 451 | Storage rules now have a clear owner. Keep them together while testing provider behavior. |

Counts include embedded tests. File length alone is a poor guide to where another split will help.

## 2. Current architecture

```mermaid
flowchart TB
  V["React · tree, grid, viewer and position editor"]
  S["Folder session · selected card, focused row and preview"]
  C["File actions and transfer controller"]
  Q["Visible thumbnails and map scanning"]
  E["Electron · IPC, dialogs, watch ordering and media"]
  W["Rust · bounded command workers"]
  A["Storage address · provider, parent and capabilities"]
  D["Directory snapshot · native names, shots and cards"]
  O["File operations · planning, execution and outcomes"]
  F[("Local files, mounted shares and SMB")]
  P["Portable device streams"]
  V --> S
  V --> C
  V --> Q
  S --> E
  C --> E
  Q --> E
  E -->|JSON lines| W
  W --> A
  A --> D
  A --> P
  W --> O
  O -->|resolve members| D
  O -->|validate targets| A
  D --> F
  O --> F
  E -->|read preview bytes| F
```

**Keep the current division of work.** React owns user intent and navigation. Electron owns desktop integration and delivery of image bytes. Rust owns native paths, shot membership, access checks and execution. There is no evidence here that a new UI framework, photo database or transport would solve the remaining problems.

### Follow one photo through the app

```mermaid
flowchart LR
  I["One native directory listing"] --> S["DSC01505 shot"]
  S --> R["DSC01505.ARW"]
  S --> J["DSC01505.ARW.jpg"]
  S --> K["DSC01505.jpg"]
  S --> X["DSC01505.xmp"]
  J --> P["Default preview card"]
  K --> C["Independent camera JPEG card"]
  R -->|original| O["Open With on RAW row"]
  P -->|displayed JPEG| V["Viewer and Open With"]
  C -->|displayed JPEG| V
  J --> G["Reviewed GPS writes"]
  K --> G
  X --> G
```

The selected card, displayed preview and operation target may differ. The alternate JPEG has its own card and can be deleted separately. GPS can update both JPEGs and the XMP together, leaving the RAW unchanged. The [scope regression test](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/gps_write.rs#L492-L519) and [session tests](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/session.test.ts#L252-L280) cover these distinctions. Preserve suffixes, physical filenames and explicit confirmation of permanent deletion through future changes.

### What happens when a save partly succeeds

```mermaid
sequenceDiagram
  participant UI as Position editor
  participant R as Rust GPS writer
  participant F as Files
  participant M as Main window
  UI->>R: Preview affected files
  R-->>UI: Paths and revisions
  UI->>R: Save coordinates against reviewed targets
  R->>F: Recheck membership and revisions
  alt Selection changed
    R-->>UI: Request fresh review
  else One JPEG is locked
    R->>F: Save XMP and writable JPEG
    R-->>UI: Completed and failed paths, updated revisions
    UI->>M: Report partial progress and refresh
    UI->>R: Retry failed paths with the same coordinates
    R->>F: Revalidate and retry only failed members
    R-->>UI: Per-file results
  end
```

[The editor](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/PositionEditor.tsx#L112-L183) merges outcomes by path, prevents a coordinate change during retry and reports partial progress. [The main session](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/useFolderSession.ts#L98-L127) refreshes after a save event even when a network watcher misses the write. This is a useful recovery model for other multi-file commands. Each physical write can succeed or fail independently.

## 3. Correctness findings

### A. Rename switches the viewer back to the grid · reproduced

[useFileActions](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/useFileActions.ts#L22-L27) assigns the result of `centerMode(selection)` to `folderView`. [centerMode](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/session.ts#L292-L294) returns the string `"grid"` or `"viewer"`. Both strings are truthy. The [rename handler](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/useFileActions.ts#L182-L219) therefore chooses `"inspect"` in both branches of the workflow. [App](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/App.tsx#L95-L101) already uses the correct explicit comparison.

I exercised the checked-out controller and session reducer in memory using a synthetic four-member shot, simulated React hook state and a mocked rename response. No files were renamed. This isolates navigation logic from the filesystem and Electron.

| Starting mode | Rename action | Mode requested | Result |
|---|---|---|---|
| Viewer | Whole shot | Inspect | **Grid**, new JPEG focused |
| Viewer | Open folder | Inspect | **Grid**, rebased JPEG focused |
| Grid | Whole shot | Inspect | Grid, as expected |
| Grid | Open folder | Inspect | Grid, as expected |

**Fix first.** Compare explicitly with `"grid"` or derive a typed post-rename navigation target from the current mode. Preserve row versus card scope independently of that mode. Add a controller-to-reducer test for the four cases above, plus an ancestor rename and an alternate JPEG. In the desktop app verify that the same rendering stays visible and its new filename is shown.

### B. Replace can act on a different file from the one reviewed · code finding

[Conflict preview](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/ops.rs#L666-L680) returns source strings. The [controller](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/transferController.ts#L12-L29) sends a choice back with the source and destination directory. The [replacement guard](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/ops.rs#L273-L298) first captures the destination revision when execution begins. It can detect changes during staging. It cannot compare the file with the version present when the conflict dialog appeared.

**Why it matters.** A second editor could save a new version while the dialog is open. Choosing Replace could then move that newer version to Trash. A changed companion set can also alter the operation's scope. This scenario was identified by inspection and has not been reproduced on a real share.

**Recommended behavior.** Return the physical source and destination members, expected revisions and expected absences in the conflict plan. If any reviewed target changes, re-prompt for the affected unit, including when Apply to remaining was selected. Preserve the existing checks during staging. Test a new destination version, an added XMP and a removed companion between preview and execution.

### C. Cross-volume moves need a final source check · code finding

[move_one](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/ops.rs#L358-L371) attempts a rename. On failure it copies, then removes the source. The [replacement path](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/ops.rs#L304-L312) checks source revision again before cleanup. The plain fallback lacks that check. A source edited during a slow copy could be removed after an older version was copied. For directories, an entry added after enumeration could be included in recursive removal.

**Recommended behavior.** Retain the source on uncertainty. Record per-file revisions, verify the staged copy and recheck the original before removing it. For a tree, remove only verified members and empty directories. Surface a retained source and its destination as a distinct recovery outcome. Test a forced rename failure, a mid-copy edit, a new nested file and a disconnected share with disposable fixtures. These are potential failure modes, not observed data loss.

### D. Verify hidden sidecars across views · test gap

[Directory enumeration](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/folders.rs#L328-L349) filters hidden entries before [projection](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/photoshot.rs#L130-L149). [Standalone sidecar lookup](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/folders.rs#L368-L374) requests a snapshot with hidden files included. A normal-looking XMP with the Windows hidden attribute could therefore be absent from displayed card membership and still be found during an operation. Test this specific case with Show hidden off and on. Ensure the confirmation always names every physical target. If membership must be filter-independent, filter displayed rows after building the member index.

## 4. Performance

### Folder opening is much better understood

The original report estimated 1,001 enumerations for a fresh projection of 1,000 unrelated JPEGs. The current [automated fixture](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/folder_cache.rs#L305-L336) includes 1,000 JPEGs plus companions and a hidden file. It asserts **one listing on each of two opens** and passed on all three CI platforms. A reopen still checks for external edits before it reuses a projection. One listing does not mean one network request.

The repository's [Ubuntu storage measurements](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/docs/storage-verification.md#L1-L26) provide useful reference points. These were recorded during branch development. They are individual observations with OS and server caches left intact. I did not repeat the storage benchmarks for this update.

| Debug backend, Ubuntu 26.04 | Visible entries | First open | Reopen | Listings per open |
|---|---:|---:|---:|---:|
| Local mixed fixture | 1,007 | 29.9 ms | 17.3 ms | 1 |
| Mounted GVfs SMB folder | 196 | 62.1 ms | 20.3 ms | 1 |

| Release viewer, Ubuntu | First thumbnail | 30 visible thumbnails | Viewer frame |
|---|---:|---:|---:|
| Local reference | 303 ms | 344 ms | 272 ms |
| Mounted SMB, slow XWayland run | 583 ms | 6,221 ms | 14,242 ms |
| Mounted SMB, updated XWayland startup | 558 ms | 1,331 ms | 1,087 ms |

The slow run logged one-second display refresh intervals. The subsequent result includes different cache and compositor conditions. **Do not infer a storage speedup ratio from these runs.** [The viewer harness](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/scripts/perf-viewer.mjs#L14-L43) measures through an animation frame after the viewer becomes ready. It covers more of the user experience than timing path resolution alone.

### The next performance target is bulk transfer

I ran [the transfer controller](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/transferController.ts#L12-L41) against in-memory dependencies that returned no conflicts and successful execution. These are call counts, with no disk or network traffic.

| Independent sources | Conflict checks | Execute calls | Total controller calls |
|---:|---:|---:|---:|
| 1 | 1 | 1 | 2 |
| 100 | 100 | 100 | 200 |
| 1,000 | 1,000 | 1,000 | 2,000 |

The multi-selection setup in [useFileActions](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/useFileActions.ts#L38-L65) adds an initial normalization request. Both [preview](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/ops.rs#L666-L680) and [execution](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/ops.rs#L496-L516) revalidate source parents and the destination via [open_directory](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/folder_cache.rs#L95-L125). For 1,000 independent sources in one parent and a separate destination, these two paths alone imply **4,000 full listing requests** under the current loop, assuming all succeed. This is a source-derived count, excluding initial planning, extra lookups and refreshes. The next benchmark should measure actual listings, bytes and elapsed time.

### What the worker limits guarantee

[The scheduler](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/workers.rs#L23-L111) has nine workers across five queues. A navigation generation cancels eligible stale reads and [GPS checkpoints](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/metadata.rs#L645-L662) let scans stop between items. Accepted mutations survive navigation.

```mermaid
flowchart LR
  I["JSON input reader"] --> F["2 foreground · preview, histogram, metadata"]
  I --> T["3 background · thumbnails"]
  I --> G["1 scan · folder GPS"]
  I --> M["1 mutation · file and GPS writes"]
  I --> C["2 control · navigation, watches, other commands"]
  V["Viewport and overscan"] --> Q["Up to 4 renderer requests"]
  Q --> I
```

- The Ubuntu backend sample recorded 10 threads including the input reader and 8,608–8,872 KiB resident memory over 40 alternating local and SMB opens. It excludes Electron, the renderer and GPU memory.
- The [renderer](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/useThumbnails.ts) retains up to 512 thumbnail results. [Electron](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/electron/media.ts#L35-L41) caps registered media paths at 4,096. [Histogram storage](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/histogram.rs#L78-L88) clears at 128 entries. These are count limits, not byte budgets.
- Each worker queue has 64 waiting slots. [The single input loop](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/lib.rs#L312-L336) submits synchronously. A full queue can delay admission to otherwise idle workers. Test this before redesigning dispatch. Four active thumbnail requests alone do not demonstrate saturation.

## 5. Suggested changes

### Plan once per batch and verify before each change

Use the same plan to solve the review gap in finding B and the repeated listing cost. Preserve per-item decisions, progress, cancellation and partial results. A batch groups work for planning. It does not imply an all-or-nothing transaction across a network share.

```mermaid
flowchart TD
  A["Selection and destination"] --> B["Rust builds one index per distinct directory"]
  B --> C["Plan physical members, conflicts and expected revisions"]
  C --> D["React collects conflict choices"]
  D --> E{"Current target matches the reviewed plan?"}
  E -->|No| R["Refresh affected unit and request a new choice"]
  R --> D
  E -->|Yes| F["Stage, publish and verify"]
  F --> G{"Move source still matches?"}
  G -->|Changed or uncertain| H["Keep source and report recovery paths"]
  G -->|Verified or copy only| J["Finish safe cleanup"]
  H --> K["Record outcomes and refresh affected folders"]
  J --> K
```

| Owner | Responsibility after the change | Check |
|---|---|---|
| Rust planner | Normalize covered sources once, index distinct parents, reserve destination names across the batch and return reviewed units. | Two inputs requesting the same output receive a deterministic conflict or distinct Keep Both names. |
| React transfer controller | Collect decisions and show progress. Track completed, skipped, failed and unattempted items separately. | Disconnect after item 3 of 10. Completed counts remain visible and untouched items are identifiable. |
| Rust executor | Recheck relevant revisions, stage each unit, publish, and retain recoverable paths on failure. Revalidate individual targets without fully relisting each directory for each item. | A changed destination prompts again. A modified source survives cleanup. |
| Folder session | Consume the affected folder set and invalidate only relevant branch data. | A transfer into an expanded sibling updates it without touching unrelated servers. |

### Keep later optimization evidence-driven

1. **Refresh only dirty tree branches.** [Tree synchronization](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/components/FileTree.tsx#L249-L283) still walks expanded paths sequentially. [App](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/App.tsx#L206-L210) reuses the active snapshot, while other expanded paths reopen. Count unrelated requests after a single sidecar change. Preserve explicit full refresh for device discovery and disconnected locations.
2. **Reduce metadata probes.** [Folder GPS stamps](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/folder_cache.rs#L232-L239) still probe every card member, including repeated paths. [Invalidation](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/folder_cache.rs#L264-L280) clears all histograms. Deduplicate probes by native identity and keep unaffected pixel results. [JPEG inspection](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/metadata.rs#L164-L177) can retry parsing when camera make is absent. Measure bytes read for exported JPEGs without EXIF before changing fallbacks.
3. **Keep the Windows read safeguards.** The [Electron mutation queue](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/electron/main.ts#L231-L235) can delay an unrelated new preview behind a long copy. Measure queue wait separately from disk reads and decode time. Narrow coordination only if traces justify the extra alias and ancestor handling. The displayed photo must remain replaceable.
4. **Avoid another broad module split.** The next useful seams are the reviewed transfer plan, the executor and the typed post-rename target. Keep [storage capabilities](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/src/storage.ts) consistent with Rust by testing clipboard paths and unopened tree branches. Continue to let Rust validate the actual target.

## 6. Verification

### Evidence for this exact commit

I checked the remote branch tips and all six issues, inspected the source and read [GitHub Actions run 51915670697](https://github.com/musukvl/amba-image-viewer/actions/runs/51915670697) for `edd0e7f`. Counts below come from the individual job logs. Each platform also passed TypeScript checks. The optional folder benchmark was ignored in each Rust suite.

| Platform | Rust unit tests passed | Rust bridge tests passed | Vitest passed | Additional CI coverage |
|---|---:|---:|---:|---|
| [Windows](https://github.com/musukvl/amba-image-viewer/actions/runs/51915670697/job/160510910445) | 123 | 2 | 66 | Windows-specific sharing and file-operation checks |
| [Ubuntu](https://github.com/musukvl/amba-image-viewer/actions/runs/51915670697/job/160510910667) | 125 | 2 | 66 | Release build and smoke test passed |
| [macOS](https://github.com/musukvl/amba-image-viewer/actions/runs/51915670697/job/160510910721) | 120 | 2 | 66 | Platform-specific test suite. Invalid-byte filename fixture excluded on APFS. |

The [independent replacement test](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/tests/bridge.rs#L110-L173) runs a separate backend process and uses a local temporary directory by default. It supports `AMBA_TEST_SHARE`. The CI configuration does not provide a real share or phone. The test does not exercise a live Electron viewer window. The rename and transfer checks for this report used in-memory inputs and mocked dependencies. No application files or photo collections were modified during verification.

### Release checklist after the follow-up

- [x] **Fix and test rename mode.** Keep the viewer open on the same JPEG after a shot, folder or ancestor rename. Keep the grid open when rename begins there.
- [x] **Protect transfer decisions and cleanup.** Test the destination-change and cross-volume scenarios in findings B and C. Verify recovery from a locked JPEG, unavailable Trash and interrupted transfer. Preserve the existing [rollback and confirmation tests](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/backend/src/ops.rs#L891-L934).
- [ ] **Run the [storage checklist](https://github.com/musukvl/amba-image-viewer/blob/edd0e7f3c0f6c54f51283ddaefc22926cbb60ca1/docs/storage-verification.md#L28-L41) on real hardware.** Include Windows mapped drives and UNC aliases, Ubuntu GVfs, a macOS mounted share and a portable device. Record the platform, commit, test result and any unsupported capability. Use disposable fixtures. Check the physical target list with hidden companions, viewer replacement, GPS retry and device reconnect.
- [ ] **Benchmark batch transfers before and after the planner change.** Compare 1, 100 and 1,000 independent inputs, plus mixed RAW/JPEG/XMP groups. Count full listings, per-target checks and command calls. Collect median and p95 elapsed times over repeated local and SMB runs with the same files. Keep cold and warm runs separate. The [measured comparison](transfer-benchmark-2026-12-26.md) includes all cases. The former planner did not finish 1,000 files within the per-sample budget.
- [x] **Reconcile the six tickets with the resulting evidence.** Link the relevant tests and measurements, record remaining limitations and distinguish work integrated into `main` from work only available on the branch.

The [released baseline](https://github.com/musukvl/amba-image-viewer/releases/tag/v0.7.0) remains the reference for comparison. This review updates the existing report in place and describes the development branch separately from the published release.
