# Development and Build

For people changing code in this repository. For product features and installation, see the [README](../../README.en.md); per-change verification logs live in [`docs/03-构建与验证记录.md`](../03-构建与验证记录.md) (Chinese).

> English translation of [`docs/05-开发与构建.md`](../05-开发与构建.md). Commands and paths are language-neutral.

## 1. Prerequisites

| Dependency | Notes |
|---|---|
| Node ≥ 18 | Frontend and packaging scripts |
| Rust stable | `rust-toolchain.toml` pins the channel; rustup switches automatically |
| C toolchain | MSVC or MinGW, available on `PATH` |
| `cargo-audit` | Required by the release gate only |

## 2. Common Commands

Frontend:

```powershell
npm install
npm run dev          # browser-only demo, in-memory mock, nothing written to disk
npm run tauri:dev    # desktop dev (Vite HMR + Tauri window)
npm run build        # tsc --noEmit + vite build
```

Rust (run from the repository root; `vaultine` is a workspace member):

```powershell
cargo test -p vault_crypto -p vault_core -p vault_bridge -p vault_sync   # crate unit tests
cargo test -p vaultine --lib                                            # desktop unit tests
cargo build -p vaultine --release          # release build
cargo build -p vault_bridge --release      # browser bridge (must sit next to vaultine.exe)
```

The browser extension needs no build: `extension/` itself is the loadable unit. After editing, click "Reload" on `chrome://extensions`.

## 3. Modules

| Module | Status |
|---|---|
| `crates/vault_crypto` (Argon2id derivation + ChaCha20-Poly1305 AEAD + zeroization) | Implemented |
| `crates/vault_core` (vault format, entry CRUD, snapshots, health check, TOTP, CSV/JSON, Bitwarden import, URL matching, password generator) | Implemented |
| `crates/vault_bridge` (Native Messaging protocol + `vaultine-bridge.exe`) | Implemented |
| `crates/vault_sync` (WebDAV client, sync decisions, Git sync for GitCode/GitHub, sanitized repo docs, HIBP breach check) | Implemented |
| Tauri IPC layer (vault, backup, import/export, hotkey, sync, Git sync, Windows Hello, native host, clipboard) | Implemented |
| React frontend (lock / list / detail / edit / health / sync / generator / settings / import-export / i18n zh+en) | Implemented, desktop and narrow layouts |
| Browser extension `extension/` (Chromium MV3 + Firefox shared code, localized via `_locales` and `i18n.js`) | Implemented; packaged as store zip, unpacked zip and Firefox zip |
| Build (debug + release) and Rust unit tests (160 total in 0.8.0) | Green — see [`docs/03-构建与验证记录.md`](../03-构建与验证记录.md) |
| Release gate `scripts/preflight.ps1` | Runs eight checks in one command |
| S3 / object storage, KeePass `.kdbx` import | Not implemented (out of current scope) |

## 4. Repository Layout

```text
23-Vaultine/
├── src/                     # React frontend (Vite)
│   ├── components/          # LockScreen / Sidebar / DetailPanel / HealthView / SettingsView / PortabilityModal ...
│   ├── i18n/                # zh/en runtime, English dictionary, backend-error translation table
│   ├── api.ts               # IPC wrapper (falls back to in-memory mock in a browser)
│   ├── format.ts            # time formatting, strength display, clipboard
│   ├── styles.css           # styles (860px narrow breakpoint)
│   └── App.tsx              # state orchestration
├── src-tauri/               # Tauri app and IPC commands
│   ├── src/lib.rs           # business commands + state, rate limiting, backup/import/export
│   ├── src/sync.rs          # WebDAV sync commands: DPAPI credential, atomic write
│   ├── src/git_sync.rs      # Git repository sync commands
│   ├── src/bridge.rs        # browser bridge: named pipe, token auth, origin re-check, save confirmation
│   ├── src/native_host.rs   # Native Messaging manifest and registry read/write
│   ├── src/hello.rs         # Windows Hello quick unlock
│   ├── src/system_events.rs # global hotkey and session events
│   ├── src/tray.rs          # tray: close to tray, menu (show / lock / quit)
│   ├── src/single_instance.rs # single-instance mutex + window activation
│   ├── src/clipboard.rs     # sensitive clipboard (write / compare / auto-clear)
│   └── tauri.conf.json      # window, CSP, packaging config
├── crates/
│   ├── vault_crypto/        # pure crypto, no I/O
│   ├── vault_core/          # vault format and domain model, no Tauri dependency
│   ├── vault_bridge/        # Native Messaging protocol + vaultine-bridge.exe
│   └── vault_sync/          # WebDAV / Git sync, decisions, repo docs, breach check
├── extension/               # Chromium MV3 extension (native ES modules, no build) + _locales
├── scripts/                 # build, packaging, gates and test scripts
├── docs/                    # architecture, format spec, build log, security audit, screenshots
│   └── en/                  # English translations of core docs
├── build-debug/             # dev compile (CARGO_TARGET_DIR)
├── build-test/              # full pre-release tests
├── build/                   # release compile / packaging
└── release/                 # release output directory (with history/)
```

Selected scripts under `scripts/`:

| Script | Purpose |
|---|---|
| `preflight.ps1` | Pre-release gate (versions, build, unit tests, zero warnings, dependency audit, signing check) |
| `pack.ps1` | Produces release assets by `-Target Desktop\|Extension\|All` and rewrites `SHA256SUMS.txt` |
| `build-store.ps1` | Builds the Microsoft Store installer with offline WebView2 (optional code signing) |
| `sign-windows.ps1` | signtool wrapper used by Tauri `signCommand`, reads `VAULTINE_SIGN_PFX` |
| `install-native-host.ps1` / `uninstall-native-host.ps1` | Register / unregister the Native Messaging host from the command line |
| `bridge-selftest.mjs` | Simulate a browser talking directly to the bridge to verify the protocol |
| `fake-webdav.mjs` / `sync-e2e.mjs` | Local fake WebDAV + end-to-end sync checks |
| `generate-selftest.mjs` | End-to-end password generation check |
| `shot-*.mjs` | Screenshot the UI with Edge + CDP (demo mode) |

## 5. Build Output Directories

Controlled by `CARGO_TARGET_DIR`. Three sibling directories keep dev incremental output from polluting release builds: `build-debug` (daily dev), `build-test` (full pre-release tests), `build` (release compile). `scripts/preflight.ps1` sets them automatically; for manual builds set it yourself:

```powershell
$env:CARGO_TARGET_DIR="$PWD\build\target"
cargo build -p vaultine --release
```

`release/` is the only release output directory; packages there must be produced from `build` artifacts and are **not committed**.

## 6. Packaging and Release

Desktop and extension are separate assets, but their **version numbers must match**:

| Asset | Version source | Contents |
|---|---|---|
| `Vaultine-Desktop-<ver>-win-x64-setup.exe` | `package.json` | NSIS installer; installs `vaultine.exe` and `vaultine-bridge.exe` |
| `Vaultine-Desktop-<ver>-win-x64-portable.zip` | same | Portable: both exes + `README.md` + `CHANGELOG.md` + docs + install notes |
| `Vaultine-Extension-<ver>.zip` | `extension/manifest.json` | Store submission package (Edge Add-ons / Chrome Web Store): runtime files only, `key` field stripped |
| `Vaultine-Extension-<ver>-unpacked.zip` | same | Unpacked build: store package + native host scripts + install notes; keeps `key` (fixed local ID) |
| `Vaultine-Extension-Firefox-<ver>.zip` | `extension/manifest.firefox.json` | Firefox MV2 build: shared runtime files + `background.html` + native host scripts |

**Changing the version requires updating all of these at once**, otherwise the gate stops you:

```text
package.json                 # UI version (Vite define) + pack.ps1 file names
package-lock.json            # root package version (2 places)
src-tauri/tauri.conf.json    # exe properties, installer DisplayVersion
src-tauri/Cargo.toml         # vaultine.exe Windows version resource
Cargo.toml (workspace)      # version.workspace for the crates
Cargo.lock                   # workspace package versions
extension/manifest.json      # extension version
extension/manifest.firefox.json # Firefox manifest version
```

Desktop and extension are packaged separately because the desktop is a heavy Rust binary that goes through installer testing, whereas the extension is plain frontend files. Combining them would force a new installer for a one-line extension change.

```powershell
pwsh -File scripts\pack.ps1                     # both
pwsh -File scripts\pack.ps1 -Target Desktop     # desktop only
pwsh -File scripts\pack.ps1 -Target Extension   # extension only
pwsh -File scripts\preflight.ps1                # gate only, no packaging
pwsh -File scripts\preflight.ps1 -Pack          # gate + desktop packaging
```

`pack.ps1` names assets by version, moves packages of other versions into `release\history\`, and recomputes `release\SHA256SUMS.txt`. Before packaging the extension it verifies `manifest_version=3`, that every file referenced by the manifest exists, the store whitelist matches (including `i18n.js` and `_locales/**/messages.json`), resolves `__MSG_*__` placeholders against the default locale before checking name/description lengths, and that the Firefox manifest version and locale keys are consistent.

`preflight.ps1` runs eight checks: (1) version consistency across `package.json` / `tauri.conf.json` / `Cargo.toml` / both extension manifests; (2) `tsc --noEmit` + `vite build`; (3) full unit tests under `build-test`; (4) release compile under `build` with zero warnings; (5) `cargo audit` + `npm audit`; (6) signing check; (7) optional packaging; (8) Microsoft Store config check (offline WebView2 + `build-store.ps1`). Pass `-SkipAudit` to skip the dependency audit locally.

Ordering matters: step (4) rebuilds `build\target\release\vaultine.exe`, so the correct order is **gate → rebuild bundle (`tauri build`) → `pack.ps1` → silent install test**. Packaging before the gate would ship assets older than the built exe.

### NSIS Installer

```powershell
$env:CARGO_TARGET_DIR="$PWD\build\target"
npx tauri build --bundles nsis
```

Output: `build\target\release\bundle\nsis\Vaultine_<ver>_x64-setup.exe`, copied by `pack.ps1` to `release\Vaultine-Desktop-<ver>-win-x64-setup.exe`. Config uses `installMode: currentUser`, Simplified Chinese installer language, installs to `%LOCALAPPDATA%\Vaultine`, no admin rights. `bundle.resources` bundles `vaultine-bridge.exe` into the install directory.

Packaging prerequisites (seen when packaging on a fresh machine):

1. `tauri build` downloads NSIS and `nsis_tauri_utils` from GitHub. Behind a slow connection, extract `nsis-3.13.zip` manually to `%LOCALAPPDATA%\tauri\nsis-3.13` (**do not** pre-create `tauri\NSIS`, or the bundler fails with `access denied (os error 5)` when renaming the extracted directory).
2. Changing `bundle.publisher` / `copyright` / `description` makes `tauri-winres` regenerate resources; it only looks for bare `windres` and `gcc`. If MinGW only ships triplet-prefixed tools, add bare-name copies under `bin`.

## 7. Build Pitfalls

Encountered on Windows + GNU toolchain:

1. **Toolchain version**: some environments ship a `rustc` older than `tauri-utils 2.11` requires; the error is not obvious. `rust-toolchain.toml` pins `channel = "stable"`.
2. **Use rlib only as crate-type**: mingw fails linking cdylib with `export ordinal too large`; the desktop app does not need staticlib/cdylib.
3. **Enable custom-protocol**: otherwise the exe connects to the `localhost` dev server and shows "connection refused".
4. **CSP and inline styles**: keep `'unsafe-inline'` in `style-src` so Vite-injected styles work.
5. **Do not resize the window at runtime in setup**: at high DPI (e.g. 200%) it collapses to 3×3; sizes belong in `tauri.conf.json`.
6. **`windows-sys` needs bare-name binutils**: `interprocess` depends on it; `dlltool` needs `as`. With triplet-prefixed MinGW tools, copy `dlltool` / `as` / `ar` / `ld` / `objdump` / `objcopy` to bare names on `PATH`.
7. **`ureq` with `native-tls` has no default TLS backend**: you must pass `.tls_connector(...)`, otherwise every `https` request fails with `no TLS backend is configured`.
8. **`tauri build` cannot find `cargo`**: the Tauri CLI uses its own PATH; prepend cargo's `bin` to `$env:PATH`.
9. **Do not show an empty window at startup**: `tauri.conf.json` creates the main window with `visible: false`; the frontend calls `boot_reveal` after painting the splash and `boot_ready` on React's first frame. WebView2 initialization takes 2–3 s; showing the window earlier looks like a black screen. Keep the two fallbacks: force-show at 4 s and force-create tray at 2.5 s.
10. **Measure boot time with `VAULTINE_BOOT_TRACE=1`**: trace points go to `%TEMP%\vaultine-boot.log` (Rust `boot_trace.rs`, frontend two rAF hooks in `main.tsx`). Nearly zero overhead when off. Take medians over several runs — a single run on the same build varies between 2.2–4.6 s.

## 8. GitHub Actions Pipelines

GitHub Actions is the only test, packaging and release entry point; local scripts are for development and troubleshooting. Two workflows chain together: **dev full tests → auto-merge into main → build/package → GitHub Release → GitCode sync**.

### 8.1 `ci.yml` (dev gate)

Triggers: `push` to any branch except `main`, PRs targeting `main` / `dev`, `workflow_dispatch`. `main` is deliberately excluded — its tests and release are handled by `release.yml`.

Job `test` (`windows-latest`, 60-minute timeout):

1. Node 20 + stable Rust + `npm ci`, caching `~/.cargo`, `build-test/target`, `build/target`;
2. Install `cargo-audit`;
3. Build `vault_bridge` release under `build/target` first (`tauri-build` validates `vaultine-bridge.exe` in `bundle.resources` when compiling `vaultine`);
4. Run `scripts/preflight.ps1`: version consistency, `tsc --noEmit` + `vite build`, full Rust tests, zero-warning release compile under `build`, `cargo audit` / `npm audit`, signing notice. On failure the last 60 lines are written to the job summary and a `::error` annotation.

### 8.2 `release.yml` (merge + package + dual-platform publish)

Triggers: `workflow_run` (CI completed), `push` to `main`, `workflow_dispatch`; concurrency group `release-main` with `cancel-in-progress: false`.

| Job | When | What |
|---|---|---|
| `merge-dev-into-main` | CI triggered by a dev push succeeded | `git merge --no-ff <dev commit>` and push `main`; skipped if already on main |
| `build-package` | Merge succeeded, or push to main / manual dispatch | Re-run full tests → `npx tauri build --bundles nsis` → `pack.ps1 -Target All` → build the signed offline-WebView2 Store installer with `build-store.ps1` only when a signing certificate is configured (otherwise skipped and never published unsigned) → verify 6 assets (7 when signed) → upload artifact |
| `publish-github` | `build-package` succeeded | Create tag (reuse if present) → `gh release create` (overwrite assets if release exists) |
| `sync-gitcode` | `publish-github` succeeded | Push main + tag to GitCode → create/update Release → upload assets |

Notes:

- Merging and tag pushing use the repository's `GITHUB_TOKEN` (`contents: write`), so they do not retrigger `push` events and cannot loop.
- Release title and body are extracted from the `## vX.Y.Z · name · date` section of `CHANGELOG.md` by `scripts/release-notes.ps1`; **write CHANGELOG before releasing**.
- The version comes from `package.json`; `preflight.ps1` enforces consistency with `tauri.conf.json`, `src-tauri/Cargo.toml`, `Cargo.lock` and extension manifests.

### 8.3 GitCode Sync

`scripts/sync-gitcode.ps1 -Tag vX.Y.Z` does four idempotent steps:

1. `git push` explicitly `refs/heads/main:refs/heads/main`;
2. push the tag only if missing remotely; reuse it if it points to the same object; if it points elsewhere, keep the remote tag and only warn (never force);
3. `GET /repos/{owner}/{repo}/releases/{tag}`: create on 404, otherwise update title and body;
4. for each asset, `GET .../upload_url?file_name=` then `PUT` upload; skip attachments that already exist.

The token comes only from the repository secret `ATOMGIT_TOKEN` (Settings → Secrets and variables → Actions) and is injected temporarily via `git -c url.https://oauth2:<token>@gitcode.com/.insteadOf=https://gitcode.com/`, never written to `.git/config`, disk or logs. If the secret is missing, `sync-gitcode` fails clearly in the job summary and exits 1; the GitHub release is unaffected.

### 8.4 Microsoft Store installer

`scripts/build-store.ps1` merges `src-tauri/tauri.microsoftstore.conf.json` (`webviewInstallMode: offlineInstaller`) on top of the
normal config and produces `release\Vaultine-Desktop-<ver>-win-x64-store-setup.exe` for Microsoft Store EXE/MSI submission.
Code signing uses optional repository secrets `WINDOWS_CERTIFICATE` (Base64 PFX) and `WINDOWS_CERTIFICATE_PASSWORD`. Without
them the release workflow skips building the Store installer entirely and never uploads or publishes an unsigned Store package;
local unsigned builds remain possible for install/uninstall testing only. See [`docs/06-Microsoft Store上架.md`](../06-Microsoft%20Store上架.md)
for Partner Center steps, installer parameters and local commands.

### 8.5 Where to Look on Failure

1. Job summary: preflight failures, asset SHA-256 values, GitCode sync results;
2. Workflow annotations: `::error title=Preflight failure::` shows the tail of the failure;
3. stdout of `publish-github` and `sync-gitcode` prints `gh release view` and the final Release links.
