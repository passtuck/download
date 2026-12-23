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

Passtuck updates itself. It checks for a new version on start, after the computer wakes up and every 4 hours, downloads it in the background and asks before restarting. You can check manually or turn automatic updates off in **Settings → Desktop app**.

| Package | How it updates |
| --- | --- |
| Windows installer | In place, silently, after the restart prompt |
| AppImage | Replaces the AppImage file |
| deb / rpm | Installs the new package, asks for your system password |
| macOS | Signed builds update in place; unsigned builds open the download page |

### Tray and startup

Closing the window keeps Passtuck running in the system tray; quit from the tray menu or **Settings → Desktop app → Quit Passtuck**. In the same tab you can launch Passtuck at system startup (optionally minimized to the tray) and turn minimize-to-tray off. The tray menu also offers update checks and *Restart to update* once a new version is downloaded.

By default the app connects to `https://app.passtuck.com`.

---

## Development

Requirements: Node.js 22+ and the web client checked out next to this repo (`../app`).

```bash
npm install
npm start
```

`npm start` builds the web client into `renderer/` the first time and opens the app. Run `npm run renderer` to rebuild it after changing `../app`.

| Command | What it does |
| --- | --- |
| `npm start` | Run the app from source |
| `npm run renderer` | Build `../app` and copy it into `renderer/` |
| `npm run build:win` / `build:mac` / `build:linux` | Package for one platform into `release/` |
| `npm run check` | Syntax-check the main process and scripts |

Environment variables: `PASSTUCK_SERVER_URL` overrides the server, `PASSTUCK_APP_DIR` points to the web client sources, `PASSTUCK_DISABLE_UPDATES=1` turns the updater off, `PASSTUCK_DEVTOOLS=1` allows DevTools in a packaged build.

### Linux build VM (Windows)

Linux packages are built in a dedicated WSL 2 machine `passtuck-build` (Ubuntu 24.04, Node 24, rpm and AppImage tooling).

| Command | What it does |
| --- | --- |
| `npm run vm:setup` | Create the VM if missing and provision it (`vm/provision.sh`) |
| `npm run vm:build` | Sync `../app` and this repo into the VM, build AppImage, deb and rpm into `release/linux/` |
| `npm run vm:shell` | Open a shell in the VM |
| `npm run vm status` | Show the VM state |
| `npm run vm remove -- --yes` | Delete the VM |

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
2. builds Windows, macOS and Linux in parallel from this repo and `passtuck/app` (`APP_REF`, default `main`),
3. uploads installers and update manifests (`latest.yml`, `latest-mac.yml`, `latest-linux.yml`),
4. publishes the release once every platform succeeded.

`npm run release -- --local` builds Windows on this machine and Linux in the VM, starts the macOS build in GitHub Actions, waits for it and publishes the release. Add `--no-mac` to skip macOS.

Versions with a suffix (`-beta.1`) are published as pre-releases and only reach apps that run a pre-release.

### CI secrets

| Secret | Required | Purpose |
| --- | --- | --- |
| `APP_DEPLOY_KEY` | yes | Read-only deploy key for `passtuck/app` |
| `WIN_CSC_LINK`, `WIN_CSC_KEY_PASSWORD` | no | Windows code signing certificate (base64 `.pfx`) |
| `MAC_CSC_LINK`, `MAC_CSC_KEY_PASSWORD` | no | Apple Developer ID certificate (base64 `.p12`) |
| `APPLE_API_KEY`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` | no | Notarization with an App Store Connect API key |

Without signing certificates the builds still work: Windows shows a SmartScreen prompt and macOS updates fall back to the download page.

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
