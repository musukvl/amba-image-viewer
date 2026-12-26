// Run against a release backend. Use only a writable test directory.
import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {once} from "node:events";
import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";

const [, , binary, parent, mode, cases = "1,100,mixed,1000", pairs = "5", budgetMs = "0"] = process.argv;
assert(binary && parent && ["before", "after"].includes(mode),
  "node scripts/perf-transfer.mjs <binary> <test parent> before|after [1,100,mixed,1000] [pairs] [budgetMs]");
assert(Number.isInteger(+pairs) && +pairs > 0 && Number.isFinite(+budgetMs) && +budgetMs >= 0);
assert(cases.split(",").every(label => ["1", "100", "mixed", "1000"].includes(label)));
const root = fs.mkdtempSync(path.join(path.resolve(parent), "AmbaTransfer-"));
const bytes = Buffer.alloc(1024, 97);
console.error("Isolated fixture", root);
async function pair(sources, destDir, names, sample, label) {
  const child = spawn(binary, [], {stdio:["pipe","pipe","inherit"], windowsHide:true});
  const stopped = once(child, "exit");
  const lines = createInterface({input:child.stdout})[Symbol.asyncIterator]();
  let calls, listings, checks;
  async function invoke(cmd, args) {
    child.stdin.write(JSON.stringify({id:++calls, cmd, args})+"\n");
    const {value} = await lines.next();
    const response = JSON.parse(value);
    assert(response.ok, response.error);
    assert(Number.isInteger(response.listings) && Number.isInteger(response.checks),
      "Use an instrumented backend built with scripts/prepare-transfer-benchmark.mjs");
    listings += response.listings;
    checks += response.checks;
    return response.result;
  }
  try {
    for (const phase of ["cold","warm"]) {
      fs.mkdirSync(destDir);
      calls = listings = checks = 0;
      const start = performance.now();
      let completed = 0;
      if (mode === "before") {
        const planned = sources.length > 1 ? await invoke("transfer_sources", {paths:sources}) : sources;
        for (const source of planned) {
          const args = {sources:[source], destDir};
          assert.deepEqual(await invoke("preview_conflicts",args), []);
          const result = await invoke("copy_paths",{...args,conflict:"keepBoth"});
          assert(!result.partialFailure, result.partialFailure);
          completed += result.outcomes.length;
          if (+budgetMs && performance.now()-start >= +budgetMs) break;
        }
      } else {
        const plan = await invoke("plan_transfer",{sources,destDir});
        assert(plan.every(item=>!item.conflict));
        const result = await invoke("copy_paths",{sources,destDir,plan,choices:plan.map(()=>"keepBoth")});
        assert(!result.partialFailure, result.partialFailure);
        completed = result.outcomes.length;
      }
      const elapsed = Math.round((performance.now()-start)*10)/10;
      if (!+budgetMs || mode === "after") assert.equal(completed,names.length);
      const expected = names.slice(0,completed);
      assert.deepEqual(fs.readdirSync(destDir).sort(), expected.sort());
      for (const name of expected) {
        const file = path.join(destDir,name);
        assert(fs.readFileSync(file).equals(bytes));
        fs.unlinkSync(file);
      }
      fs.rmdirSync(destDir);
      console.log(JSON.stringify({mode,label,sample,phase,elapsed,calls,listings,checks,completed}));
    }
  } finally {
    child.stdin.end();
    await stopped;
  }
}
try {
  for (const label of cases.split(",")) {
    const mixed = label === "mixed";
    const count = mixed ? 25 : Number(label);
    const dir = path.join(root,"src"), dest = path.join(root,"dst");
    fs.mkdirSync(dir);
    const names = [], sources = [];
    for(let i=0;i<count;i++) {
      const stem = "capture"+i;
      for(const suffix of mixed ? [".ARW",".ARW.jpg",".jpg",".xmp"] : [".jpg"]) {
        const name = stem+suffix;
        names.push(name);
        fs.writeFileSync(path.join(dir,name),bytes,{flag:"wx"});
      }
      sources.push(path.join(dir,stem+(mixed?".ARW":".jpg")));
    }
    try {
      for(let i=1;i<=Number(pairs);i++) await pair(sources,dest,names,i,label);
    } finally {
      for(const name of names) {
        for(const base of [dir,dest]) {
          const file=path.join(base,name);
          if(fs.existsSync(file) && fs.readFileSync(file).equals(bytes)) fs.unlinkSync(file);
        }
      }
      if(fs.existsSync(dest)) fs.rmdirSync(dest);
      fs.rmdirSync(dir);
    }
  }
} finally {
  fs.rmdirSync(root);
}
