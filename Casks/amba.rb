cask "amba" do
  arch arm: "arm64", intel: "x64"

  version "0.9.1"
  on_macos do
    sha256 arm:   "6b456c43aaecf6f3f64719351a883571f27f38cd72b547dbe0ddad976d2bdfd6",
           intel: "7f37af5f85b51d5b7596118b994ae4439428ced620b0ebfe3b2deed2694b1e82"
  end

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
