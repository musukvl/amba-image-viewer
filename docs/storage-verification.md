# Storage verification

Ubuntu 26.04, debug Rust tests. Cold means the first open in a new backend process. The operating system and server caches were left intact. These are individual observations, not throughput guarantees.

| Folder | Entries | First open | Reopen | Directory enumerations |
| --- | ---: | ---: | ---: | ---: |
| Local temporary folder, 1,000 JPEGs plus companions and hidden file | 1,007 visible | 29.9 ms | 17.3 ms | 1 each |
| Mounted GVfs SMB photo folder, read only during test | 196 | 62.1 ms | 20.3 ms | 1 each |

Run `npm run backend:test -- one_enumeration_per_open -- --nocapture` for the generated fixture. For an existing folder run `AMBA_BENCH_FOLDER=/path/to/folder npm run backend:test -- measure_opens -- --ignored --nocapture`. Both calls deliberately revalidate the listing. The projection and member lookups use the native names retained during that enumeration.
