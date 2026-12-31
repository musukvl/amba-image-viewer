# Amba Image Viewer

Amba is a desktop photo viewer and file manager for macOS, Windows and Linux. Open a folder and start browsing your photos without importing them into a catalog.

Keep Sony RAW files, JPEGs and XMP sidecars together as a single **photoshot**. Inspect camera settings, rate your favorites, see where photos were taken and export different crops without changing the original image.

[Download Amba](https://github.com/musukvl/amba-image-viewer/releases/latest) · [Installation](#installation) · [User guide](docs/getting-started.md)

## Folder view

![Nine photos of Norway, including colorful ships, a mossy forest and snowy mountains. The file tree groups the selected JPEG with its RAW file, XMP sidecar and two crop profiles.](assets/screenshots/folder.png)

## Image view

![An orange helicopter above snowy mountains near Tromsø, with camera settings and the approximate location on the map](assets/screenshots/viewer.png)

Map © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright)

## Installation

Choose the package for your platform from the [latest release](https://github.com/musukvl/amba-image-viewer/releases/latest).

### macOS · Apple Silicon

Open the ARM64 `.dmg` and drag **Amba** into **Applications**. If you use Homebrew, install it with these commands.

```sh
brew tap musukvl/amba https://github.com/musukvl/amba-image-viewer.git
brew trust --cask musukvl/amba/amba
brew install --cask musukvl/amba/amba
```

### Windows · x64

Download and run the `.exe` installer. Launch **Amba** from the Start menu or right-click a folder in Explorer and choose **Open with Amba**. On Windows 11, look under **Show more options**.

### Linux · x64

**Ubuntu and Debian** — Open the `.deb` with your software installer and choose **Install**. Launch **Amba** from the applications menu.

**AppImage** — Download the `.AppImage`, mark it as executable in the file’s permissions and double-click it to run Amba. To use the terminal instead, save the download as `Amba.AppImage` and run these commands in the same folder.

```sh
chmod +x Amba.AppImage
./Amba.AppImage
```

## Learn more

[Browse and manage files](docs/getting-started.md) · [Edit and export photos](docs/photos.md) · [Build from source](docs/development.md)
