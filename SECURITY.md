# Security Policy

## Reporting a Vulnerability

Please **do not** open a public issue for security vulnerabilities.

- Use GitHub's private vulnerability reporting: open the repository's **Security → Report a vulnerability** form (<https://github.com/AZE-BlackCore/Vaultine/security/advisories/new>).
- If that is unavailable, contact the maintainers via the repository profile and ask for a private channel before sharing details.

Please include:

- affected version (desktop app and/or extension) and Windows version;
- a description of the issue and its impact;
- reproduction steps or a proof of concept;
- any suggested fix or mitigation you have in mind.

We aim to acknowledge reports within 7 days and to keep you informed while a fix is developed. Please allow reasonable time for a fix and release before public disclosure. We will credit reporters in the release notes unless you prefer to stay anonymous.

## Scope

In scope:

- the desktop application (Rust core, Tauri shell, frontend UI);
- the browser extension and its native messaging bridge (`vaultine-bridge`);
- the vault file format and cryptographic design (Argon2id key derivation, ChaCha20-Poly1305 encryption, header authentication);
- sync features: WebDAV and Git repository sync (credential handling, token storage, sanitized repository documents);
- supply-chain issues in our build, packaging or release workflow.

Out of scope:

- issues that require the attacker to already run code as your Windows user or with administrator rights (see the threat boundary below);
- missing code signing on developer builds / installer warnings;
- third-party services (GitCode, GitHub, WebDAV providers) outside our control;
- social engineering or physical access beyond the documented threat model.

## Security Model and Threat Boundary (Summary)

Vaultine is a local-first password manager. The full security audit and design notes are in [`docs/04-安全审计.md`](docs/04-安全审计.md) (Chinese) and [`docs/01-架构设计.md`](docs/01-架构设计.md).

- **At rest**: the vault is one file with a plaintext header (KDF parameters and salt) and ChaCha20-Poly1305 ciphertext. The header is authenticated as additional data. The master password is never written to disk.
- **In memory**: decrypted plaintext stays in the Rust process; keys are held in locked pages and zeroized on lock, system lock, user switch, sleep or screen off.
- **Sync**: only the encrypted `.vault` bytes are uploaded. WebDAV credentials and Git access tokens are encrypted with Windows DPAPI bound to the current Windows account; Git tokens are injected only for the `git` network call and never persist in `.git/config`. Repository documents written by manual sync are sanitized.
- **Extension**: the extension stores no credentials. It requests them from the desktop over local native messaging only on user action, with domain matching and an unlocked vault; autofill per site is opt-in.
- **Boundary**: Vaultine protects against someone who finds your device, other Windows accounts on the same machine, and exfiltrated cloud-drive copies. It does **not** protect against malware running under your Windows account or an administrator-level process reading the vault file directly while it is unlocked.

## Dependency and Release Security

- Every change and release runs `cargo audit` as part of preflight.
- Release assets are built by GitHub Actions from tagged `main`, and SHA-256 sums are published alongside the assets.
- The installer and executables are currently unsigned; verify hashes before running downloaded assets.
