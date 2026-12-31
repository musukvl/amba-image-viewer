# Build and run Amba

Use the Node.js version specified by `engines.node` in [package.json](../package.json), npm and [stable Rust](https://rustup.rs/) with Cargo. Run the commands below from the repository root.

On Ubuntu, install the GIO development files for the build and Xvfb and xauth for desktop tests.

```sh
sudo apt install pkg-config libglib2.0-dev xvfb xauth
```

## Run from source

Install the locked dependencies and launch the development app.

```sh
npm ci
npm run dev
```

To try a production build, stop the development app and run

```sh
npm run build
npm start
```

Pass a folder or file after `--`, for example `npm start -- ./scripts/fixtures`. The development and checkout launchers disable Electron’s sandbox. Use trusted files and test installed packages with their normal launcher.

## Test locally

| Goal | Command |
| --- | --- |
| Run TypeScript tests | `npm test` |
| Run backend tests | `npm run backend:test` |
| Check startup after building | `npm run smoke` |
| Exercise the interface after building | `npm run test:gui` |
| Run the local release suite, including a fresh build | `npm run verify:release` |

GUI tests can change the clipboard. Use a disposable desktop session. On Linux, the release suite starts its own virtual displays. For a standalone GUI run, use

```sh
xvfb-run -a -s '-screen 0 1600x1000x24' npm run test:gui
```

## Package and publish

Run `npm run dist -- --publish never` to build packages for the current platform in `release/`. Follow the [local release checklist](local-release.md) before publishing.

For a trial build across platforms, run [Release](../.github/workflows/release.yml) on a branch. To publish, align the application version in the npm and Cargo manifests and lockfiles, then push a matching release tag from the tested commit on `main`. The tag format is `vX.Y.Z`.

After publication, check the [release downloads](https://github.com/musukvl/amba-image-viewer/releases/latest) and the [Homebrew cask](../Casks/amba.rb). Pull the automated cask update before preparing another release.
