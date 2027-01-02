# Contributing to Vaultine

Thanks for your interest in Vaultine! This guide covers the development workflow, how to run checks locally, and what a good pull request looks like. By participating you agree to follow our [Code of Conduct](CODE_OF_CONDUCT.md); for security issues please read [SECURITY.md](SECURITY.md) first.

## Branch Model

| Branch | Purpose |
|---|---|
| `dev` | Integration branch and the latest state of development. **All feature work targets `dev`.** |
| `main` | Stable release line. Only receives tested merges from `dev` (performed by the Release workflow). |

1. Create a short-lived topic branch **from the latest `dev`**: `feat/<slug>`, `fix/<slug>`, `docs/<slug>` or `chore/<slug>`.
2. Keep one branch focused on one change, and keep it under ~3 days / ~400 changed lines where practical.
3. Open a pull request **against `dev`** (never directly against `main`).
4. Once merged, delete the topic branch.

## Local Setup

Prerequisites and commands are documented in [`docs/05-开发与构建.md`](docs/05-开发与构建.md) (Chinese; commands and paths are language-neutral). In short:

- Windows 10/11 x64, Node.js 22+, Rust (stable, MSVC toolchain), Git for Windows, `cargo-audit`.
- `npm ci` to install frontend dependencies.
- `cargo build -p vault_bridge --release` to build the browser bridge (a Tauri resource prerequisite).

## Checks Before Submitting

Run the same checks that CI runs:

```powershell
# Full preflight (frontend type-check/build, Rust tests, version consistency, security audit, packing checks)
pwsh -NoProfile -File scripts/preflight.ps1
```

Pass `-SkipAudit` to skip `cargo audit` when you are offline. A green preflight is required before opening a pull request.

## Pull Request Expectations

- Describe **what** changed and **why**, and how you verified it (commands and outcomes).
- UI changes: include screenshots (light and dark theme if relevant). Keep all user-visible strings translatable — the desktop app and extension are bilingual (Simplified Chinese / English), so add both Chinese source text and its English entry (`src/i18n/en.core.ts`, `extension/i18n.js`) and localized manifest strings in `extension/_locales/`.
- Security-relevant changes (crypto, KDF, storage, sync, IPC, native messaging, permissions): update [`docs/04-安全审计.md`](docs/04-安全审计.md) and add or update tests. Do **not** include real vaults, tokens, credentials or personal data in tests, screenshots or issues.
- Keep the public-facing `README.md` / `README.en.md` accurate: installation, usage, security boundaries and limitations only; anything about building and architecture belongs in `docs/`. When you change a feature, a limitation or a version number, update both READMEs in the same pull request.
- Commit messages follow Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`, `ci:`), with breaking changes marked `!` and described in the footer.
- If the version changes, bump every place consistently (package.json, Tauri config, Cargo manifests/lockfile, extension manifests, README badges/download names, CHANGELOG, release assets) according to SemVer: compatible additions → MINOR, compatible fixes → PATCH, breaking changes → MAJOR.

## Continuous Integration and Releases

- Pushing to `dev` triggers [CI](https://github.com/AZE-BlackCore/Vaultine/actions/workflows/ci.yml), which runs the full test suite on Windows.
- When CI succeeds, [Release](https://github.com/AZE-BlackCore/Vaultine/actions/workflows/release.yml) merges `dev` into `main`, builds the NSIS installer, portable build and extension packages, and publishes a GitHub Release.
- After the GitHub release succeeds, the same assets are synced to the GitCode release mirror, and the Release workflow dispatches a `vaultine-release` event to the [Vaultine-Website](https://github.com/AZE-BlackCore/Vaultine-Website) repository so the download page is updated and redeployed automatically. Build artifacts can also be downloaded from the workflow run's Artifacts.

## Reporting Bugs and Requesting Features

Use the issue templates (Bug report / Feature request). For bugs, include the Vaultine version, Windows version, reproduction steps, expected vs. actual behavior and relevant logs. Never paste passwords, tokens or vault contents — redact them first.

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
