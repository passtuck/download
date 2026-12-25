<p align="center">
  <img src="docs/assets/banner.png" alt="Passtuck on a phone and in the browser" width="100%">
</p>

<h1 align="center">Passtuck for desktop</h1>

<p align="center">
  Team password manager for Windows, macOS and Linux.<br>
  End-to-end encrypted vault, 2FA codes, sharing with roles, offline access and auto-lock.
</p>

<p align="center">
  <a href="https://github.com/passtuck/download/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/passtuck/download?label=latest&color=5c3efc"></a>
  <a href="https://github.com/passtuck/download/actions/workflows/release.yml"><img alt="Release build" src="https://github.com/passtuck/download/actions/workflows/release.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/license-AGPL--3.0-5c3efc"></a>
  <a href="https://www.bestpractices.dev/projects/18620"><img alt="OpenSSF Best Practices" src="https://www.bestpractices.dev/projects/18620/badge"></a>
</p>

<p align="center">
  📖 <a href="https://docs.passtuck.com/en/apps/desktop.html"><b>Documentation</b></a>
</p>

## Download

| Platform | Package |
| --- | --- |
| **Windows** 10/11 (x64) | [Passtuck-Setup-x64.exe](https://github.com/passtuck/download/releases/latest/download/Passtuck-Setup-x64.exe) |
| **macOS** 11+ (Apple Silicon and Intel) | [Passtuck-universal.dmg](https://github.com/passtuck/download/releases/latest/download/Passtuck-universal.dmg) |
| **Linux** any distro | [Passtuck-x86_64.AppImage](https://github.com/passtuck/download/releases/latest/download/Passtuck-x86_64.AppImage) |
| **Linux** Ubuntu, Debian, Mint | [Passtuck-amd64.deb](https://github.com/passtuck/download/releases/latest/download/Passtuck-amd64.deb) |
| **Linux** Fedora, openSUSE, RHEL | [Passtuck-x86_64.rpm](https://github.com/passtuck/download/releases/latest/download/Passtuck-x86_64.rpm) |

These links always point to the newest version. Older builds are on the [releases page](https://github.com/passtuck/download/releases).

### Install

- **Windows**: run the installer. If SmartScreen shows "Windows protected your PC", click *More info → Run anyway*.
- **macOS**: open the `.dmg` and drag Passtuck to Applications. On first launch macOS may say it cannot verify the developer: open *System Settings → Privacy & Security* and click *Open Anyway*.
- **AppImage**: `chmod +x Passtuck-x86_64.AppImage && ./Passtuck-x86_64.AppImage`
- **deb**: `sudo apt install ./Passtuck-amd64.deb`
- **rpm**: `sudo dnf install ./Passtuck-x86_64.rpm`

### Updates

Passtuck checks for a new version on start and every 4 hours. You can check manually or turn automatic updates off in **Settings → Desktop app**. Every downloaded file is compared with the hash from the release before it is started.

| Package | How it updates |
| --- | --- |
| Windows installer | Downloads in the background, installs silently after the restart prompt or when you quit |
| AppImage | Replaces the AppImage file |
| deb / rpm, macOS | Tells you about the new version and opens the download page |

### Tray and startup

Closing the window keeps Passtuck running in the system tray; quit from the tray menu or **Settings → Desktop app → Quit Passtuck**. In the same tab you can launch Passtuck at system startup (optionally minimized to the tray) and turn minimize-to-tray off. The tray menu also offers update checks and *Restart to update* once a new version is downloaded.

The app only connects to `https://app.passtuck.com`, and to GitHub to look for updates.

---

## Development

The app is written in Rust with [Slint](https://slint.dev), without a browser engine. The code is in [`native/`](native), see [its README](native/README.md) for the layout.

Requirements: stable Rust, and Node.js 22+ for packaging. On Linux also `pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev`.

| Command | What it does |
| --- | --- |
| `cargo run --release` in `native/` | Run the app from source |
| `cargo test --workspace` in `native/` | Run the tests |
| `npm ci && npm run build` | Build and package for the current system into `release/` |

`PASSTUCK_DISABLE_UPDATES=1` turns the update check off.

The previous Electron version (up to 1.0.4) is still in `src/`.

## Releasing

One command cuts a release. Every installed app picks it up automatically.

```bash
npm run release              # 1.2.3 → 1.2.4
npm run release -- minor     # 1.2.3 → 1.3.0
npm run release -- major     # 1.2.3 → 2.0.0
npm run release -- 2.0.0-beta.1
npm run release -- --wait    # also follow the CI run until the release is live
```

It bumps the version, commits, tags `vX.Y.Z` and pushes. GitHub Actions then:

1. creates a draft release with download links and generated notes,
2. tests, builds and starts the app on Windows, macOS and Linux,
3. uploads installers, update manifests (`latest.yml`, `latest-mac.yml`, `latest-linux.yml`) and a build provenance attestation,
4. publishes the release once every platform succeeded.

Versions with a suffix (`-beta.1`) are published as pre-releases and only reach apps that run a pre-release.

The builds are not signed with a paid certificate yet: Windows shows a SmartScreen prompt and macOS asks to confirm the first launch.

## Repositories

| Repository | What it is |
|---|---|
| [backend-go](https://github.com/passtuck/backend-go) | API server in Go and PostgreSQL |
| [app](https://github.com/passtuck/app) | Web client and all client-side cryptography |
| [extension](https://github.com/passtuck/extension) | Browser extension for Chrome and Firefox |
| [download](https://github.com/passtuck/download) | Desktop app for Windows, macOS and Linux |

## Contributing

Bug reports, ideas and pull requests are welcome. See [CONTRIBUTING.md](docs/CONTRIBUTING.md) and the [Code of Conduct](docs/CODE_OF_CONDUCT.md).

## Security

Please do not report vulnerabilities in public issues. See [SECURITY.md](docs/SECURITY.md) for how to report them privately.

## License

Copyright © 2026 Passtuck.

Passtuck is licensed under the [GNU Affero General Public License v3.0](LICENSE). You may use, study, change and share it, including running it as a service. If you run a modified version for other people over a network, you must offer them its source code under the same license.

"Passtuck" and the Passtuck logo are trademarks of the project and are not covered by the code license. A public fork or hosted service needs its own name.
