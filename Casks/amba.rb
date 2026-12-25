cask "amba" do
  arch arm: "arm64", intel: "x64"

  version "0.6.2"
  on_macos do
    sha256 arm:   "7c6598e690a573c8500fd1c29e2691928854ec4924100c405a489f98f6f465f4",
           intel: "3b3828743a51539ccdec4cf1c78000e9b0e21a9b86ee9b553a8b81a5bba42293"
  end

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
