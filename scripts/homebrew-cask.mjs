import { readFileSync } from "node:fs";

const { tag_name: tag, assets } = JSON.parse(readFileSync(0, "utf8"));
const repository = process.env.GITHUB_REPOSITORY;
if (!/^[\w.-]+\/[\w.-]+$/.test(repository) || !/^v\d+\.\d+\.\d+$/.test(tag)) {
  throw new Error("Expected GITHUB_REPOSITORY and a stable vX.Y.Z release");
}

const version = tag.slice(1);
function dmg(arch) {
  const name = `Amba-${version}-mac-${arch}.dmg`;
  const asset = assets.find((item) => item.name === name);
  if (!Number.isSafeInteger(asset?.id) || !/^sha256:[a-f0-9]{64}$/.test(asset.digest)) {
    throw new Error(`Missing release asset or SHA-256 digest for ${name}`);
  }
  return { id: asset.id, sha256: asset.digest.slice(7) };
}

const arm = dmg("arm64");
const intel = dmg("x64");
const homepage = `https://github.com/${repository}`;
// Private release downloads require the asset API and the installer's own token.
const isPrivate = process.env.REPOSITORY_PRIVATE !== "false";
const url = isPrivate
  ? `url "https://api.github.com/repos/${repository}/releases/assets/#{arch}",
      header: ["Accept: application/octet-stream", "Authorization: Bearer #{ENV["HOMEBREW_GITHUB_API_TOKEN"]}"]`
  : `url "${homepage}/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg"`;

console.log(`cask "amba" do
  arch arm: "${isPrivate ? arm.id : "arm64"}", intel: "${isPrivate ? intel.id : "x64"}"

  version "${version}"
  on_macos do
    sha256 arm:   "${arm.sha256}",
           intel: "${intel.sha256}"
  end

  ${url}
  name "Amba"
  desc "Image-first file manager"
  homepage "${homepage}"

  app "Amba.app"
end`);
