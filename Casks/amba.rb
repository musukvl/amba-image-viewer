cask "amba" do
  arch arm: "arm64", intel: "x64"

  version "0.6.4"
  on_macos do
    sha256 arm:   "45549cc89574158e92434a39c63d3be3c43b0ba82d7ba9f72040eb17d52c3bc1",
           intel: "a176371fe3faf7e9d36813eb79e814fa4b5fb9679203bd17aa087902c4fe12e2"
  end

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
