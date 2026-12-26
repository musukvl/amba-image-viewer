# Batch transfer benchmark · 26 December 2026

**For 100 independent JPEGs the planner reduced full directory listings from 401 to 4 and backend calls from 201 to 2.** Physical conflict checks stayed at 200. On the mapped share, the observed cold median fell from 67.1 s to 9.5 s. The pushed code check measured 7.86 s for the same SMB batch. A single local JPEG was slightly slower in the first comparison. With one file both planners already use two calls and four listings.

The measurements support batching multi-file requests. The next performance question is the cost of per-file metadata and copy operations on the share. Counts are more reliable than precise speed ratios because the runs overlapped with other tests, builds and share traffic.

## Before and after batching

Windows release builds used [374d81b](https://github.com/musukvl/amba-image-viewer/tree/374d81b345f1fb7e5a2ca2455db45d623a781b43) as the baseline. The first after run measured the development version of the batch planner that became [cb2933f](https://github.com/musukvl/amba-image-viewer/tree/cb2933f4697d8ec7410dde1f09b882e9f28840ca), before the final no-overwrite publication and review handling changes. A separate run below checks the pushed revision. [Raw samples](transfer-samples-2026-12-26.csv) identify each series as before, after or final.

Times are **median / p95 in milliseconds**. Five cold/warm pairs per row. Completed counts refer to physical files per sample. Ranges show the minimum and maximum across samples.

| Storage | Inputs | Planner | Completed | Listings | Checks | Calls | Cold ms | Warm ms |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| local | 1 | before | 1 | 4 | 2 | 2 | 33.2 / 35.0 | 15.2 / 18.7 |
| local | 1 | after | 1 | 4 | 2 | 2 | 44.1 / 48.3 | 16.8 / 19.1 |
| local | 100 | before | 100 | 401 | 200 | 201 | 3,871.3 / 5,011.3 | 4,129.0 / 5,041.6 |
| local | 100 | after | 100 | 4 | 200 | 2 | 775.1 / 805.0 | 815.1 / 818.8 |
| local | 25 shots | before | 100 | 101 | 200 | 51 | 1,522.3 / 1,705.2 | 1,754.7 / 1,897.9 |
| local | 25 shots | after | 100 | 4 | 200 | 2 | 686.4 / 898.5 | 696.6 / 794.4 |
| local | 1000 | before | 112–241 | 449–965 | 224–482 | 225–483 | **>** 60,116.4 / **>** 60,378.7 | **>** 60,320.3 / **>** 60,424.8 |
| local | 1000 | after | 1000 | 4 | 2000 | 2 | 7,614.2 / 8,210.5 | 7,376.0 / 22,347.1 |
| SMB | 1 | before | 1 | 4 | 2 | 2 | 436.1 / 884.9 | 482.8 / 861.7 |
| SMB | 1 | after | 1 | 4 | 2 | 2 | 200.9 / 225.3 | 177.8 / 189.7 |
| SMB | 100 | before | 100 | 401 | 200 | 201 | 67,073.6 / 70,614.7 | 68,188.5 / 75,598.5 |
| SMB | 100 | after | 100 | 4 | 200 | 2 | 9,456.5 / 11,975.8 | 7,951.7 / 10,662.7 |
| SMB | 25 shots | before | 100 | 101–102 | 200 | 51 | 29,158.5 / 39,082.7 | 27,035.1 / 28,854.6 |
| SMB | 25 shots | after | 100 | 4 | 200 | 2 | 5,888.5 / 9,357.2 | 7,531.6 / 9,074.5 |
| SMB | 1000 | before | 1 | 5 | 2 | 3 | **>** 143,645.8 / **>** 162,868.5 | **>** 144,131.5 / **>** 150,001.2 |
| SMB | 1000 | after | 1000 | 4 | 2000 | 2 | 132,962.9 / 136,508.6 | 126,628.1 / 144,443.0 |

**The original 1,000-input runs were cut short.** The 60 s budget was checked after completing each unit, including its initial planning time. On SMB, preparing the original selection and copying the first file alone exceeded that budget. Greater-than values are lower bounds on completion times, computed from the observed partial times. The counts in these rows cover only completed work. There is no measured end-to-end baseline or speedup ratio at 1,000. The new planner finished the entire fixture in every sample.

## Pushed code check

The same counter injection and fixtures ran against cb2933f. The rows below also use five pairs. The additional 1,000-input SMB check used one pair and completed all 1,000 files with four listings, 2,000 checks and two calls. It took 139,905.1 ms cold and 134,252.4 ms warm. A single pair cannot establish a p95.

| Storage | Inputs | Listings | Checks | Calls | Cold median / p95 ms | Warm median / p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| local | 1 | 4 | 2 | 2 | 25.6 / 29.3 | 9.1 / 14.0 |
| local | 100 | 4 | 200 | 2 | 733.7 / 935.2 | 698.1 / 796.4 |
| local | 25 shots | 4 | 200 | 2 | 600.8 / 843.0 | 561.9 / 804.8 |
| local | 1000 | 4 | 2000 | 2 | 6,530.1 / 7,611.2 | 6,421.5 / 8,506.9 |
| SMB | 1 | 4 | 2 | 2 | 227.4 / 284.1 | 260.4 / 763.8 |
| SMB | 100 | 4 | 200 | 2 | 7,862.1 / 10,400.4 | 7,221.1 / 8,631.9 |
| SMB | 25 shots | 4 | 200 | 2 | 6,333.2 / 6,639.9 | 7,032.8 / 7,472.8 |

## Method and limitations

- Each test copied independent 1 KiB files to an empty destination on the same storage. The mixed fixture selected 25 RAWs, each accompanied by a processed JPEG, camera JPEG and stem XMP. All variants used the same deterministic filenames and payloads, with separate disposable directories. These are filesystem tests, so the data does not represent photo decoding or realistic RAW sizes.
- Cold means the first transfer in a new backend process after spawn. Warm repeats with the same process, sources and an emptied destination. OS and server caches stayed intact. The clock covers the request through the final JSON response. Fixture creation, destination verification and cleanup are outside it.
- A listing counts full directory enumerations in the folder listing function. A check counts one destination conflict observation per physical member during review or execution. It does not include every stat, canonicalization, authorization check, byte read, or SMB packet. Calls count JSON-lines requests. Additional Electron navigation and refresh are outside the harness.
- Median is the third ordered sample. Nearest-rank p95 is the fifth, also the maximum. Concurrent tests and SMB cache behavior affected elapsed time. The table covers successful copies into an empty folder. Replacement, rollback and verified cross-volume moves have different costs.
- The [storage log](storage-verification-2026-12-26.md) covers the separate destructive-operation tests. The review and decision flow is covered by the [controller tests](../src/transferController.test.ts).

## Reproduce

Use a baseline checkout at 374d81b in the sibling directory `baseline` and the scripts in this report's checkout, with backend code at cb2933f. [Preparation](../scripts/prepare-transfer-benchmark.mjs) copies the specified crate to a temporary directory, adds the two counters there and prints the path. Build each temporary crate in release mode. The [runner](../scripts/perf-transfer.mjs) creates a unique subdirectory inside the supplied writable parent and verifies copied names and bytes before cleanup.

```powershell
$before = node scripts/prepare-transfer-benchmark.mjs "../baseline/backend"
$after = node scripts/prepare-transfer-benchmark.mjs "backend"
cargo build --release --locked --manifest-path "$before/Cargo.toml"
cargo build --release --locked --manifest-path "$after/Cargo.toml"
node scripts/perf-transfer.mjs "$before/target/release/amba-backend.exe" $parent before 1,100,mixed 5
node scripts/perf-transfer.mjs "$before/target/release/amba-backend.exe" $parent before 1000 5 60000
node scripts/perf-transfer.mjs "$after/target/release/amba-backend.exe" $parent after 1,100,mixed,1000 5
```

Set `$parent` to a disposable local folder and repeat with a writable mapped share. The last optional argument sets the baseline budget in milliseconds. Use zero for uncapped runs. To obtain the missing baseline distribution, reserve an isolated share and enough time for all ten full legacy transfers.
