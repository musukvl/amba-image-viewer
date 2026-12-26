cask "amba" do
  arch arm: "arm64", intel: "x64"

  version "0.9.0"
  on_macos do
    sha256 arm:   "38d5c6331ed98d12289f3c3c8ef08bf79e6f2c0c34e76120861f9f8167f6afa8",
           intel: "ce6aade603b6f508bf59637d5281256e774a396b2a5580c94661f21d8429ed56"
  end

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
