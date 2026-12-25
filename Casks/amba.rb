cask "amba" do
  arch arm: "936777224", intel: "936777230"

  version "0.6.0"
  on_macos do
    sha256 arm:   "bda87d4d676bb2b83880db9bdf8a411778bf47ed6e37708adda744e0c916fda7",
           intel: "ec54193736539dac4cd6e6dc92bfdde6164156ee60f1e369b83f6d3d848acbe9"
  end

  url "https://api.github.com/repos/musukvl/amba-image-viewer/releases/assets/#{arch}",
      header: ["Accept: application/octet-stream", "Authorization: Bearer #{ENV["HOMEBREW_AMBA_TOKEN"]}"]
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
