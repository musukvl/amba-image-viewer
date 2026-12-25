import { spawnSync } from "node:child_process";
import { expect, test } from "vitest";

const arm = { id: 101, name: "Amba-1.2.3-mac-arm64.dmg", digest: `sha256:${"a".repeat(64)}` };
const intel = { id: 102, name: "Amba-1.2.3-mac-x64.dmg", digest: `sha256:${"b".repeat(64)}` };

function generate(assets, isPrivate = true) {
  return spawnSync(process.execPath, ["scripts/homebrew-cask.mjs"], {
    input: JSON.stringify({ tag_name: "v1.2.3", assets }),
    encoding: "utf8",
    env: {
      ...process.env,
      GITHUB_REPOSITORY: "owner/viewer",
      REPOSITORY_PRIVATE: String(isPrivate),
      HOMEBREW_GITHUB_API_TOKEN: "test-secret",
    },
  });
}

test("private cask pairs both asset IDs with their digests and defers authentication to brew", () => {
  const { status, stdout } = generate([intel, arm]);
  expect(status).toBe(0);
  expect(stdout).toContain('arch arm: "101", intel: "102"');
  expect(stdout).toContain('version "1.2.3"');
  expect(stdout).toContain(`arm:   "${"a".repeat(64)}"`);
  expect(stdout).toContain(`intel: "${"b".repeat(64)}"`);
  expect(stdout).toContain("https://api.github.com/repos/owner/viewer/releases/assets/#{arch}");
  expect(stdout).toContain('ENV["HOMEBREW_GITHUB_API_TOKEN"]');
  expect(stdout).not.toContain("test-secret");
});

test("public releases use direct DMG links without credentials", () => {
  const { status, stdout } = generate([arm, intel], false);
  expect(status).toBe(0);
  expect(stdout).toContain('arch arm: "arm64", intel: "x64"');
  expect(stdout).toContain("https://github.com/owner/viewer/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg");
  expect(stdout).not.toContain("Authorization");
});

test("missing DMGs and invalid checksums prevent cask generation", () => {
  for (const assets of [[arm], [arm, { ...intel, digest: "sha256:abcd" }]]) {
    const { status, stderr, stdout } = generate(assets);
    expect(status).not.toBe(0);
    expect(stderr).toContain(intel.name);
    expect(stdout).toBe("");
  }
});
