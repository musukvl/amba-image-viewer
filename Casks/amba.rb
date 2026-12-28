cask "amba" do
  version "1.1.0"
  sha256 "01a4ad31536f8f8802d92390fd2eb71ddde8538b632a5fdf55a3ce144fb26fed"

  url "https://github.com/musukvl/amba-image-viewer/releases/download/v#{version}/Amba-#{version}-mac-arm64.dmg"
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  depends_on arch: :arm64

  app "Amba.app"
end
