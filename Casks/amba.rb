cask "amba" do
  arch arm: "arm64", intel: "x64"

  version "0.6.3"
  on_macos do
    sha256 arm:   "2a14aa1f7a5f42d95dce236c09c3081a04b25b85dacd0545b28cfe35b0bc91e0",
           intel: "ce6a4da5a0bc7196150ac103f202ee9e2b4d49b56ab94e8ec30df3ecfeb21c72"
  end

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-#{arch}.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
