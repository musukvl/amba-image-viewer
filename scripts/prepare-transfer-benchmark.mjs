// Make an isolated instrumented crate from either transfer implementation.
// Usage: node scripts/prepare-transfer-benchmark.mjs <path to backend>
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import assert from "node:assert/strict";

const input = process.argv[2];
assert(input, "Pass the backend directory of the revision to measure");
const root = fs.mkdtempSync(path.join(os.tmpdir(), "amba-bench-"));
for (const name of ["Cargo.toml", "Cargo.lock", "src"]) {
  fs.cpSync(path.join(input, name), path.join(root, name), { recursive: true });
}

function inject(file, anchor, code) {
  const target = path.join(root, "src", file);
  const source = fs.readFileSync(target, "utf8");
  assert.equal(source.split(anchor).length, 2, "Expected exactly one occurrence of " + anchor);
  fs.writeFileSync(target, source.replace(anchor, code + "\n" + anchor));
}

// The counters belong to the thread processing the request. Do not count
// unrelated thumbnail or watcher traffic.
inject("lib.rs", "pub fn run_backend()", `
thread_local! {
    static COUNT_LIST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static COUNT_TARGET: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}`);
inject("lib.rs", "let _ = backend.write_json(&response);", `
let mut response = response;
response["listings"] = json!(COUNT_LIST.with(|n| n.replace(0)));
response["checks"] = json!(COUNT_TARGET.with(|n| n.replace(0)));`);
inject("folders.rs", "let reader = fs::read_dir(&canonical)",
  "crate::COUNT_LIST.with(|n| n.set(n.get() + 1));");
const count = "crate::COUNT_TARGET.with(|n| n.set(n.get() + 1));";
if (fs.existsSync(path.join(root, "src/ops/transfer.rs"))) {
  inject("ops/transfer.rs", "let observed = Review::new(&target);", count);
} else {
  inject("ops.rs", "if primary_dest.exists() && !same_path(&unit.primary, &primary_dest)", count);
  inject("ops.rs", "if extra_dest.exists() && !same_path(extra, &extra_dest)", count);
}
console.log(root);
