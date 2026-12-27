cask "amba" do
  arch arm: "arm64", intel: "x64"

  version "1.0.0"
  on_macos do
    sha256 arm:   "59f5fbebb989c0af02d32b4c4ab0d583d06d90957a01924a3ec9ce65f44fe032",
           intel: "3928cb1998c93d997cd8a0d5e058566e460e5380d0c9d1347c899dcba13cd536"
  end

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
