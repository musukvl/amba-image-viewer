cask "amba" do
  arch arm: "arm64", intel: "x64"

  version "0.8.0"
  on_macos do
    sha256 arm:   "de58c2dd123274bd0a974eb1844d0b13bc4d2603ef77bf3625cf8e836a0a09a6",
           intel: "6dcc6f6c0ef2822ef58de3505411221fe82a5eb7b4e9ac32428671cd6fd8d1cf"
  end

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
