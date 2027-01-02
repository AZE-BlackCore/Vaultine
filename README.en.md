English | [简体中文](README.md)

<div align="center">
  <h1>Vaultine</h1>
  <p><strong>Your passwords live in one encrypted file on your own machine — no account, no cloud.</strong></p>
  <p>
    <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-0.8.1-2563eb?style=flat-square" alt="Version 0.8.1" /></a>
    <a href="https://github.com/AZE-BlackCore/Vaultine/actions/workflows/ci.yml"><img src="https://github.com/AZE-BlackCore/Vaultine/actions/workflows/ci.yml/badge.svg?branch=dev" alt="CI (dev)" /></a>
    <a href="https://github.com/AZE-BlackCore/Vaultine/actions/workflows/release.yml"><img src="https://github.com/AZE-BlackCore/Vaultine/actions/workflows/release.yml/badge.svg" alt="Release" /></a>
    <img src="https://img.shields.io/badge/license-MIT-2563eb?style=flat-square" alt="License: MIT" />
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078d4?style=flat-square" alt="Windows 10/11 x64" />
    <img src="https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square" alt="Tauri 2" />
    <img src="https://img.shields.io/badge/Rust-1-000000?style=flat-square" alt="Rust" />
  </p>
  <p>
    <a href="https://gitcode.com/AZE-BlackCore/Vaultine/releases/tag/v0.8.1">Download 0.8.1</a> ·
    <a href="https://gitcode.com/AZE-BlackCore/Vaultine">GitCode</a> ·
    <a href="https://github.com/AZE-BlackCore/Vaultine">GitHub</a> ·
    <a href="CHANGELOG.md">Changelog</a> ·
    <a href="docs/01-%E6%9E%B6%E6%9E%84%E8%AE%BE%E8%AE%A1.md">Architecture (zh)</a> ·
    <a href="docs/04-%E5%AE%89%E5%85%A8%E5%AE%A1%E8%AE%A1.md">Security audit (zh)</a>
  </p>
</div>

---

Vaultine is a local-first password manager: your vault lives in **one encrypted file** (`personal.vault`) on your computer, and only the master password you chose can open it. Compared with browser "remember password", it adds password history, a security health check, TOTP, vault snapshots, and WebDAV / Git repository sync. The browser extension can fill login forms, save new accounts and generate strong passwords — yet it stores no credentials itself and asks the desktop app every time.

## Table of Contents

- [Features](#features)
- [Screenshots](#screenshots)
- [Quick Start](#quick-start)
- [Usage Guide](#usage-guide)
- [Security & Privacy](#security--privacy)
- [Known Limitations](#known-limitations)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [License](#license)

## Features

- **Entries**: title, username, password, URL, notes, tags, favorites; password changes automatically keep up to 5 historical values.
- **Password generator**: random passwords (configurable length and character sets) and passphrases (4–12 common English words); randomness comes from the OS cryptographic RNG, and the extension reuses the same implementation.
- **Global hotkey & tray**: `Ctrl+Alt+V` (default) brings up the window with the search box focused; closing hides to the tray, where the vault can be locked in one click.
- **Security health check**: scores strength and entropy per entry, flags weak / common / reused / near-duplicate / stale (over a year) / plain-HTTP entries; one-click Have I Been Pwned check sends only the first 5 hex characters of the SHA-1 hash.
- **Two-factor codes**: built-in TOTP, refreshed every 30 seconds, no external library.
- **Vault snapshots**: a full copy is archived before every save (up to 5), and you can preview an entry's title and username of a snapshot before rolling back.
- **Import / Export**: export to CSV / JSON (without passwords by default); import auto-detects Bitwarden (JSON / CSV), Vaultine JSON and generic CSV.
- **Browser filling**: Chrome / Edge / Chromium and Firefox; credentials are fetched from the desktop app only when "user clicked + domain matched + vault unlocked"; per-site autofill can be enabled.
- **WebDAV sync**: the encrypted file itself is what gets uploaded; supports three-way per-entry auto merge, conflict copies, delete tombstones and scheduled sync.
- **Git repository sync (GitCode / GitHub)**: commits the encrypted `.vault` as a single file to an HTTPS Git repository (private repos on GitCode or GitHub); the commit history is your version history, viewable and restorable from the UI. On manual sync it also maintains a sanitized `README.md` and `CHANGELOG.md` at the repository root; manual sync only, ciphertext only.
- **Windows Hello quick unlock**: an auxiliary sign-in for the vault (cannot be used to create a vault).
- **Themes**: one-click switch between dark and eye-care themes, stored locally.
- **Bilingual interface**: both the desktop app and the browser extension support Simplified Chinese and English. Switch in the desktop app under Settings → Interface & language (remembered locally; follows the system language on first use); the extension follows the browser UI language, and its manifest name/description are localized via `_locales`.

## Screenshots

> Screenshots below were taken on 0.5.0. 0.5.1 added the theme toggle to the top bar and "About" to the sidebar; 0.6.0 added the "Git repository" tab under Sync (0.8.0 supports both GitCode and GitHub); 0.8.0 added the language switch and English docs, and 0.8.1 turned Settings into a grouped sidebar page and made Password Health a three-column layout. Refer to the app for the current UI.

| Desktop main window | Narrow layout |
|---|---|
| ![Desktop main window with new entry panel](docs/screenshots/window-newentry-desktop.webp) | ![Narrow detail panel](docs/screenshots/window-newentry-mobile.webp) |
| **Browser extension** | **WebDAV sync** |
| ![Extension popup](docs/screenshots/extension-popup-main.webp) | ![WebDAV sync panel](docs/screenshots/sync-webdav.webp) |
| **Settings · Snapshots** | **Windows Hello unlock** |
| ![Snapshots](docs/screenshots/settings-history.webp) | ![Windows Hello unlock](docs/screenshots/hello-lockscreen.webp) |

## Quick Start

### Requirements

- Windows 10 / 11 x64 (UI built on WebView2, included in Windows 11 and usually present with Edge on Windows 10)
- Desktop app and browser extension **ship with the same version number**

### Installation

Download the 0.8.1 assets from [GitCode Release v0.8.1](https://gitcode.com/AZE-BlackCore/Vaultine/releases/tag/v0.8.1) (also published on [GitHub Releases](https://github.com/AZE-BlackCore/Vaultine/releases/tag/v0.8.1)):

| File | Purpose |
|---|---|
| `Vaultine-Desktop-0.8.1-win-x64-setup.exe` | Installer, installs to `%LOCALAPPDATA%\Vaultine`, no admin rights required |
| `Vaultine-Desktop-0.8.1-win-x64-portable.zip` | Portable build, unzip and run; both exes must stay in the same folder |
| `Vaultine-Extension-0.8.1.zip` | Browser extension (Chrome / Edge / Chromium) · **store submission package**: only runtime files, for Edge Add-ons / Chrome Web Store |
| `Vaultine-Extension-0.8.1-unpacked.zip` | Unpacked build of the same extension: includes native host registration scripts and install notes, for local loading before store availability |
| `Vaultine-Extension-Firefox-0.8.1.zip` | Firefox build of the same extension (Manifest V2, load unpacked / temporary) |
| `SHA256SUMS.txt` | SHA-256 manifest for all assets of this release |

```powershell
Get-FileHash .\Vaultine-Desktop-0.8.1-win-x64-setup.exe -Algorithm SHA256   # verify the hash
```

> The installer and executables are not code-signed; SmartScreen may warn about an unknown publisher. Verify the hash before allowing it to run.

### Data Locations

- Vault: `%APPDATA%\io.vaultine.desktop\vaults\personal.vault` (self-contained; header carries KDF parameters and salt; **to back up, copy this single file**).
- Snapshots: `%APPDATA%\io.vaultine.desktop\history\` (latest 5).
- Sync settings (`sync\`, including WebDAV settings and Git repository settings / encrypted token) and Windows Hello material (`hello.secret`) are bound to the current Windows account and do not need backup; Git sync keeps a local mirror repository under `git\repo\` (ciphertext and commits only) that is removed when Git sync is disconnected. Uninstalling or deleting the program does not remove these files automatically.

## Usage Guide

### 1. First Run and Daily Use

Launch Vaultine and set a master password (**never written to disk, never uploaded, cannot be recovered**). Click "New entry", fill in title, username, password and URL, then save. Copied passwords are cleared from the clipboard after 60 seconds; the vault locks after 10 minutes idle.

### 2. Installing the Browser Extension

1. When installing from a store (Edge Add-ons / Chrome Web Store): open `edge://extensions` (Chrome: `chrome://extensions`) and note the extension ID on the card. The extension is not listed in stores yet; use the unpacked build below.
2. Unpacked (local / not yet listed): unzip `Vaultine-Extension-0.8.1-unpacked.zip` into a fixed folder, enable Developer mode in `edge://extensions` (Chrome: `chrome://extensions`) and choose "Load unpacked"; the local extension ID is fixed to `idpikjolgodadenagichknphpbffkkhp`. `Vaultine-Extension-0.8.1.zip` is the store submission package containing runtime files only, for uploading to Edge Add-ons / Chrome Web Store: it ships without native host scripts and with the manifest `key` field stripped (Edge Add-ons validation rejects a manifest containing `key`); use `Vaultine-Extension-0.8.1-unpacked.zip` for local loading (keeps `key`, so the local ID is fixed).
3. Open the desktop app under **Security settings → Browser extension**, enter the extension ID and click "Register with browsers", then restart the browser. Register once per browser profile; the desktop app allows up to 3 IDs at a time (enter each browser's own ID when Chrome, Edge and a store build are used together).
4. For Firefox, unzip and load temporarily at `about:debugging#/runtime/this-firefox`, then register with `native-host\install-native-host.ps1` from the extension package.

### 3. Configuring WebDAV Sync

Open "Sync" in the sidebar, enter the WebDAV directory URL, username and app password → Save & enable → Sync now; optional auto-sync every 15 minutes / 30 minutes / 1 hour. `http://` URLs are rejected by default; self-hosted LAN DAV requires explicitly allowing plaintext HTTP.

### 4. Configuring Git Repository Sync (GitCode / GitHub)

First make sure Git for Windows is installed and on `PATH`, then create a private repository on GitCode or GitHub and an access token with read/write repository permission. Open "Sync" → "Git repository (GitCode / GitHub)" tab, fill in the HTTPS repository URL, branch (default `main`), file path inside the repo (default `vault/personal.vault`) and the access token → Test connection → Save & enable → Sync now.

- The platform is detected from the URL: `https://github.com/<user>/<repo>.git` uses GitHub (Personal Access Token, classic or fine-grained, with repo read/write; git auth username `x-access-token`); `https://gitcode.com/<user>/<repo>.git` uses GitCode / GitLab-style auth (GitCode access token; auth username `oauth2`). A badge in the top-right corner shows the detected platform.
- "Sync now" decides the direction automatically: if only one side changed, it uploads or downloads that side; if both changed (or the local side first connects to a repository that already holds a vault), it stops and lets you choose which side wins instead of overwriting silently.
- Every upload creates a commit and writes (overwrites) `README.md` and `CHANGELOG.md` at the repository root: the former explains the repository contents, current status and recovery steps; the latter lists each upload / restore with version number, size and action in reverse chronological order. Both files ship in the same commit as the `.vault`, so no extra version record is produced.
- These two documents are sanitized: the device ID is masked to its first 4 characters (e.g. `3f2a****`), and only version number, UTC time, byte size, action and short commit hash are written — never local paths, Windows username, hostname, email, tokens or credentials embedded in the repository URL; original commit messages of old commits are not copied into the documents.
- "Load version history" lists commits that changed `.vault`; "Restore" fetches that version locally and creates a new commit (refreshing `README.md` and `CHANGELOG.md`) without rewriting existing history.
- "Disconnect" only removes local settings, token and the local mirror repository; it never modifies the remote repository.

### 5. Security Checkup and Rollback

Review password health and run the breach check in Security settings; preview and roll back whole-vault snapshots under "Snapshots"; migrate from Bitwarden or other password managers under "Import / Export".

## Security & Privacy

- **Local encryption**: the master password is never written to disk; `Argon2id (64 MiB × 3 passes × 4 lanes) + random salt` derives a 32-byte file key; the file is "plaintext header + ChaCha20-Poly1305 ciphertext" with the entire header as additional authenticated data.
- **Memory protection**: decrypted plaintext lives only in this process; on lock it is zeroized immediately via `zeroize`, key pages are locked in memory, and system lock / user switch / sleep / screen off wipe keys at once.
- **Write safety**: writes go through "temp file → flush → atomic rename"; 3 consecutive wrong master passwords trigger exponential backoff (up to 30 seconds).
- **WebDAV**: the raw `.vault` bytes are uploaded without decrypting in between; sync credentials are encrypted with Windows DPAPI bound to the current Windows account.
- **Git repository sync**: only the encrypted `.vault` bytes are committed — no master password or plaintext ever enters the repository or its history. `README.md` and `CHANGELOG.md` written on manual sync are sanitized (device ID masked to its first 4 characters; no local paths, usernames, hostnames, emails or credentials; timestamps in UTC) and hold only version, size, action and short commit hash; new commit messages also mask the device ID. The access token is stored separately encrypted with Windows DPAPI and injected into request headers only for the `git` network call — **never written into** the local mirror's `.git/config` and never shown back in the UI. Repository URLs must be `https://` without username or token; GitHub and GitCode tokens authenticate as `x-access-token` / `oauth2` respectively based on the repository host.
- **Privilege boundary**: the UI process has a restricted IPC capability set; file I/O and export run in Rust. Export omits passwords and TOTP by default; exporting passwords shows a plaintext warning and tightens file permissions.
- **No data collection**: no account, no registration, no cloud upload, no telemetry; external requests happen only when you trigger them — Have I Been Pwned, your WebDAV server, or local `git` talking to the repository you configured.
- **Threat boundary**: protects against someone who finds your device, other Windows accounts on the same machine, and cloud-drive copies that get exfiltrated; it does **not** protect against malware already running under your Windows account or an administrator-level process reading the vault file directly.

## Known Limitations

- **Manual sync only**: Git repository sync currently only runs via "Sync now", with no scheduled sync; requires Git for Windows on `PATH`; repository URLs must be HTTPS; supports GitCode and GitHub (`github.com` uses GitHub auth, other hosts are treated as GitCode / GitLab-style `oauth2`; other hosts are not verified).
- **Bounded change log**: `CHANGELOG.md` in the repository keeps only the latest 20 entries (including the current one); older versions remain available in Git commit history. `README.md` and `CHANGELOG.md` are overwritten on every manual sync — do not edit them by hand in the repository.
- **No auto merge**: Git repository sync compares the whole ciphertext (Git blob fingerprint); when both sides changed you choose the direction manually; restoring an old version pushes a new commit rather than moving the branch pointer.
- WebDAV sync is implemented internally without external tools: the server must support `PROPFIND` (depth 0), `GET`, `PUT`, `MKCOL`; per-entry auto merge requires an unlocked vault, a previous sync baseline and all three copies decryptable, otherwise you choose the direction manually.
- Since 0.5.0 the vault format is v2; 0.4.x and earlier cannot open it. 0.5.0 can open and upgrade a v1 vault in place, and the upgrade is one-way.
- **A forgotten master password cannot be recovered**; there is no reset path.
- Windows Hello is off by default and only assists sign-in; it must be re-enabled after changing the master password.
- Import supports Bitwarden (unencrypted JSON / CSV), Vaultine JSON and generic CSV; KeePass `.kdbx` and 1Password 1PIF are not implemented.
- Only the latest 5 snapshots and 5 historical passwords per entry are kept.
- The browser extension package is prepared for Edge Add-ons validation (`Vaultine-Extension-0.8.1.zip` is the runtime-only store submission package), but the extension is not listed in stores yet; load it unpacked from `Vaultine-Extension-0.8.1-unpacked.zip`. Once installed from a store, the extension ID shown at `edge://extensions` must be registered again in the desktop app — each browser profile registers separately, and switching Windows account, profile or machine requires re-registering.
- With per-site autofill enabled, an XSS-compromised site can read the password as soon as it is filled (an inherent trade-off of autofill; off by default).
- The installer and executables are not code-signed; the perMachine installation mode under `Program Files` is not packaged or verified.
- Scheduled sync does not run while the app is fully exited; tombstones are kept for 1 year, up to 500 entries.
- Window rounding uses Windows 11 DWM rounded corners; it is square on Windows 10.

## Documentation

| Document | Contents |
|---|---|
| [`CHANGELOG.md`](CHANGELOG.md) | Release history |
| [`PRIVACY.en.md`](PRIVACY.en.md) / [`PRIVACY.md`](PRIVACY.md) | Browser extension privacy policy (English / 简体中文) |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | How to contribute, dev workflow and CI |
| [`SECURITY.md`](SECURITY.md) | Responsible disclosure and security model |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Community code of conduct |
| [`docs/en/DEVELOPMENT.md`](docs/en/DEVELOPMENT.md) | Prerequisites, commands, layout, packaging and CI (English) · 中文原版：[`docs/05-开发与构建.md`](docs/05-开发与构建.md) |
| [`docs/en/ARCHITECTURE.md`](docs/en/ARCHITECTURE.md) | Layers, IPC contract, state model and persistence (English) · 中文原版：[`docs/01-架构设计.md`](docs/01-架构设计.md) |
| [`docs/en/VAULT_FORMAT.md`](docs/en/VAULT_FORMAT.md) | Byte layout, header, KDF, AEAD, payload and format evolution (English) · 中文原版：[`docs/02-Vault文件格式规范.md`](docs/02-Vault文件格式规范.md) |
| [`docs/en/SECURITY_AUDIT.md`](docs/en/SECURITY_AUDIT.md) | Security audit: verified controls, 16 fixes, threat model, bridge/sync/Hello/import boundaries (English) · 中文原版：[`docs/04-安全审计.md`](docs/04-安全审计.md) |
| [`docs/03-构建与验证记录.md`](docs/03-构建与验证记录.md) | Verification logs of each change (zh) |
| [`docs/20270101-Vaultine-0.8.0-全量测试与打包验证.md`](docs/20270101-Vaultine-0.8.0-全量测试与打包验证.md) | 0.8.0 full test, bilingual UI verification and asset hashes (zh) |
| [`docs/20270101-国际化-双语界面与英文文档.md`](docs/20270101-国际化-双语界面与英文文档.md) | 0.8.0 internationalization design notes (zh) |

## Contributing

Issues and pull requests are welcome. Every push to `dev` runs the full test suite on GitHub Actions ([CI](https://github.com/AZE-BlackCore/Vaultine/actions/workflows/ci.yml)); once green it auto-merges into `main`, where [Release](https://github.com/AZE-BlackCore/Vaultine/actions/workflows/release.yml) packages and publishes to both GitHub and GitCode and notifies the [website](https://aze-blackcore.github.io/Vaultine-Website/) to sync and redeploy. Build artifacts are also downloadable from the corresponding workflow run's Artifacts. See [`CONTRIBUTING.md`](CONTRIBUTING.md) for the development workflow and [`docs/05-开发与构建.md`](docs/05-开发与构建.md) for commands. Security-related changes should update [`docs/04-安全审计.md`](docs/04-安全审计.md) and add tests. When reporting an issue, include the version, Windows version, reproduction steps and relevant logs.

## License

Open source under the [MIT License](LICENSE).
