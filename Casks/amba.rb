cask "amba" do
  arch arm: "939878682", intel: "939878684"

  version "0.6.1"
  on_macos do
    sha256 arm:   "85c5b815a9d57ff1e28c6e18fa7ca177dd724aac216c9784e6a27fce05e7f3ab",
           intel: "20e47bf7c6edf5bc62b18fc1102e65a94b3718421052a3bfb981a3aa5d3d9f23"
  end

  url "https://api.github.com/repos/musukvl/amba-image-viewer/releases/assets/#{arch}",
      header: ["Accept: application/octet-stream", "Authorization: Bearer #{ENV["HOMEBREW_GITHUB_API_TOKEN"]}"]
  name "Amba"
  desc "Image-first file manager"
  homepage "https://github.com/musukvl/amba-image-viewer"

  app "Amba.app"
end
