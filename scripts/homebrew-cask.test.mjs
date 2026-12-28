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

test("private cask uses the ARM64 asset ID and defers authentication to brew", () => {
  const { status, stdout } = generate([arm]);
  expect(status).toBe(0);
  expect(stdout).toContain('version "1.2.3"');
  expect(stdout).toContain(`sha256 "${"a".repeat(64)}"`);
  expect(stdout).toContain("depends_on arch: :arm64");
  expect(stdout).toContain("https://api.github.com/repos/owner/viewer/releases/assets/101");
  expect(stdout).toContain('ENV["HOMEBREW_GITHUB_API_TOKEN"]');
  expect(stdout).not.toContain("test-secret");
});

test("public cask requires only the Apple Silicon DMG and ignores legacy Intel assets", () => {
  const { status, stdout } = generate([arm], false);
  expect(status).toBe(0);
  expect(stdout).toContain("depends_on arch: :arm64");
  expect(stdout).toContain(`sha256 "${"a".repeat(64)}"`);
  expect(stdout).toContain("https://github.com/owner/viewer/releases/download/v#{version}/Amba-#{version}-mac-arm64.dmg");
  expect(stdout).not.toContain("Authorization");
  expect(stdout).not.toMatch(/intel|x64|#\{arch\}/);
  expect(generate([intel, arm], false).stdout).toBe(stdout);
});

test("a missing ARM64 DMG or invalid checksum prevents cask generation", () => {
  for (const assets of [[], [intel], [{ ...arm, digest: "sha256:abcd" }]]) {
    const { status, stderr, stdout } = generate(assets);
    expect(status).not.toBe(0);
    expect(stderr).toContain(arm.name);
    expect(stdout).toBe("");
  }
});
