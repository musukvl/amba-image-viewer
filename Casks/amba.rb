cask "amba" do
  arch arm: "arm64", intel: "x64"

  version "0.7.0"
  on_macos do
    sha256 arm:   "e6008728e115b44b00aa487004b664a3db67515e59e2dc480578146aab64edca",
           intel: "8978d44ba54b74c294bda18436a6faeecbe53dd598dc9ede6f91dbb6da976f4a"
  end

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
