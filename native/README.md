# Passtuck Native

The desktop client in pure Rust with Slint, without a browser engine. It is being ported from the Electron shell and `app/`, and is meant to look exactly like them.

Works: sign in (secret key, 2FA, several accounts), recovery with the recovery key, folders and groups (create, rename, move, delete), favorites, search, tags, entries of every type, 2FA codes, bank cards, create, edit, delete, move, trash, password generator, teams, three languages, both themes, team (settings, logo, members, roles, offboarding, key hand-over), password check, activity log, access to folders and groups, data requests by link, change approvals, notes on sessions, plan and billing (paying opens the browser), opening saved entries without a connection (read only, master password, encrypted copy kept for 30 days), a small window by the tray icon like the browser extension, the screens for a team that requires 2FA or is still connecting, settings (profile, language, theme, password change, sessions, 2FA with backup codes, recovery key, secret key, import, export, profile picture, Telegram, site icons, starting with the system, tray), lock after a chosen idle time, unlocking with a PIN, a 2FA code or without a password, offline mode (an encrypted copy opens with the master password, read-only, views are logged and sent later).
Updates come from GitHub releases with a checked hash; accounts, secret keys and settings move over from the Electron app on first start. The program only talks to app.passtuck.com. Installers are made by `node scripts/native.mjs` in the repository root.

## Layout

```
crates/
  core/            no network, no interface
    src/crypto/    key derivation, encryption, sealed keys
    src/security/  password generator, strength, 2FA codes
    src/vault/     entries, folders, cards, search, the draft of an edited entry
  api/             requests to the server, one file per area
  desktop/
    src/app/           start, state, events, background work
    src/features/      one module per screen or area
    src/platform/      window, clipboard, settings file, system key storage, printing
    src/presentation/  how data turns into text, colours and icons
    src/dev/           scripted runs, only with the `bench` feature
    ui/                markup: theme, components, features, window, assets
    locales/           texts in three languages
scripts/           tools for developers
vendor/            patched Slint renderer
```

`desktop` depends on `api` and `core`, `api` depends on `core`, and `core` depends on neither.

## Commands

- `cargo test --workspace` checks the crypto against data made by the web client (`crates/core/tests/fixtures/vectors.json`, throwaway account), the editor, 2FA codes and formatting.
- `cargo build --release` builds the app.
- `node scripts/strings.mjs` copies the needed texts from `../../app/src/i18n` into `crates/desktop/locales/strings.json`. Run it after using a new key.
- `PASSTUCK_SERVER_URL` points the app at another server. A remote server must use https.
- `PASSTUCK_DATA_DIR` moves the settings file, which holds the emails of the accounts used here (up to 8), the language and the theme. The account's secret key is kept in the system password storage (Windows Credential Manager, macOS Keychain, Secret Service on Linux), never in that file. The record for quick unlock is kept there too: the encryption key sealed with a secret that the server gives out only after the right PIN or code. With "No lock" that secret is stored next to it, so whoever uses the system account can open the vault.

`vendor/i-slint-renderer-software` is version 1.19.1 with three changes: `fonts/vectorfont.rs` draws glyphs at fractional sizes and raises text contrast to match Chromium, and `corners.rs` (called from `api.rs`) rounds the window corners.
- Several accounts: accounts left open stay in memory only and are switched without a password; locking, the lock timer and quitting close all of them. When the current account has "No lock", the timer still closes the other accounts that do have a lock. Removing an account from the device also deletes its secret key and quick unlock record from the system password storage.
- `app/tasks.rs` drops the result of any background request that was started for another account.
