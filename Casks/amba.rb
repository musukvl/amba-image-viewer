cask "amba" do
  version "1.0.0"
  sha256 "59f5fbebb989c0af02d32b4c4ab0d583d06d90957a01924a3ec9ce65f44fe032"

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-arm64.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  depends_on arch: :arm64

  app "Amba.app"
end
