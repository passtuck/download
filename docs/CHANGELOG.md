# Changelog

## 1.0.5

- The app is rewritten in Rust without a browser engine: the installer is about ten times smaller, it starts faster and uses less memory.
- Accounts, secret keys and settings move over from the previous version on the first start. A quick unlock PIN has to be set again.
- A small window next to the tray icon for quick access to entries.
- Sessions can have a note, for example "Work laptop".
- Ending all other sessions also turns off quick unlock on those devices.
- macOS: the menu bar icon is no longer a white square.

## 1.0.4

- Offline mode: entries can be viewed, searched and copied without internet, including after a restart.
- Entries viewed offline are added to the activity log when the connection returns.
- The encrypted offline copy can be turned off in Settings → Desktop app.
- Bank card details can be requested by link.

## 1.0.3

- Secret key: an optional second key that protects your account together with the master password.
- Passkeys saved by the browser extension are shown in entries and included in encrypted exports.
- Input fields take the full width of the form.

## 1.0.2

- Linux: launch at login works when the program path contains special characters.
- Security: updated electron-updater, electron-builder and nested dependencies with known vulnerabilities.
- Release files get a build provenance attestation.

## 1.0.1

- Maintenance release: more reliable macOS builds and release tooling.

## 1.0.0

- First release for Windows, macOS and Linux with background updates.
- Tray icon, close to tray and launch at login.
- Hardened packaged app: Electron fuses are set and debug switches are blocked.
