# Vaultine Architecture

> English translation of [`docs/01-架构设计.md`](../01-架构设计.md), with a short update note for changes after 0.3.0. Chinese remains the authoritative source.
>
> Document version 0.3.0 · code: `crates/` + `src-tauri/` + `src/` · updated for 0.8.0 (sync crates, bridge crate, i18n)

## 1. Layers and Boundaries

```text
┌──────────────────────────── React frontend (src/) ─────────────────────────┐
│  Lock screen · list · detail/edit · password health · sync settings ·      │
│  generator · settings · i18n (zh / en)                                     │
│  Holds only UI state, never the master key; plaintext passwords exist      │
│  briefly only when a single entry is opened.                               │
└───────────────────────────────┬────────────────────────────────────────────┘
                    Tauri IPC (JSON commands)
┌───────────────────────────────┴────────────────────────────────────────────┐
│  src-tauri/src/lib.rs                                                      │
│  AppState { Mutex<Option<Vault>>, vault_path }                             │
│  Responsibilities: argument validation, error-to-string mapping, turning   │
│  Vault failures into messages the frontend can show.                       │
│  Also: tray / hotkey / system events, sync orchestration, native host,     │
│  Windows Hello, browser bridge listener.                                   │
└───────────────────────────────┬────────────────────────────────────────────┘
┌───────────────────────────────┴────────────────────────────────────────────┐
│  crates/vault_core                                                         │
│  Vault (file I/O / crypto orchestration / entry CRUD / snapshots)          │
│  model (Entry / EntryPreview / health check), totp (RFC 6238), import,     │
│  portable export/import, merge, backup, generator                           │
│  No Tauri dependency; unit-testable and reusable from a CLI.               │
├────────────────────────────────────────────────────────────────────────────┤
│  crates/vault_crypto                                                       │
│  Argon2id derivation · ChaCha20-Poly1305 AEAD · Zeroizing buffers ·        │
│  constant-time comparison · no I/O, no serialization.                      │
├────────────────────────────────────────────────────────────────────────────┤
│  crates/vault_sync                                                         │
│  WebDAV client, Git repository sync (GitCode / GitHub), conflict decision, │
│  breach check (Have I Been Pwned k-anonymity), sanitized repo docs.        │
├────────────────────────────────────────────────────────────────────────────┤
│  crates/vault_bridge                                                       │
│  Native messaging host shared by the extension and the desktop app.        │
└────────────────────────────────────────────────────────────────────────────┘
```

Key constraints:

1. **Keys never leave Rust.** The frontend cannot obtain the master password, DEK or the full plaintext payload.
2. **Lists never return passwords.** `EntryPreview` has no `password` field (guarded by unit tests).
3. **Lock means wipe.** `Vault::lock()` drops `Zeroizing<[u8;32]>` and `Payload`; memory is zeroized.

## 2. IPC Contract

Core vault commands (as of 0.3.0; later versions add TOTP, health/breach, backup/restore, import/export, hotkey, sync, Git sync, Windows Hello, native host, bridge save confirmation and clipboard commands — see `src-tauri/src/lib.rs` for the full list):

| Command | Input | Returns | Notes |
|---|---|---|---|
| `app_status` | — | `{ exists, path, meta }` | Reads only the header; does not run Argon2 |
| `create_vault` | `password` | `VaultMeta` | At least 8 characters; rejects if the file exists |
| `unlock_vault` | `password` | `VaultMeta` | Failures uniformly return "wrong master password or file is corrupted" |
| `lock_vault` | — | — | Zeroizes key and payload |
| `list_entries` | — | `EntryPreview[]` | No passwords |
| `get_entry` | `id` | `Entry` | Plaintext returned only when the user opens an entry |
| `save_entry` | `entry` | `id` | Create or update, writes to disk and appends a snapshot |
| `delete_entry` | `id` | — | Writes to disk and appends a snapshot |
| `toggle_favorite` | `id` | `bool` | |
| `totp_code` | `id` | `{ code, remaining } \| null` | Polled once per second by the frontend |
| `vault_health` | — | `HealthReport` | Weak / reused / stale / TOTP coverage |
| `change_password` | `old_password, new_password` | — | New salt and full re-encryption |
| `generate_password` | `length, upper, lower, digits, symbols` | `string` | Rejection sampling for uniformity |

Additional command families in 0.8.0: `generate_passphrase`, `breach_check`, `list_backups` / `restore_backup` / `backup_preview`, `export_entries` / `import_file`, `set_hotkey` / `hotkey_status`, `sync_*`, `git_sync_*`, `hello_*`, `native_host_*`, `confirm_bridge_save`, `copy_secret`, `touch_activity`, `set_close_to_tray`.

## 3. Frontend State Model

`App.tsx` is the single orchestrator:

- `locked / meta`: lock state and file metadata; locking clears `entries / report / detail`.
- `entries: EntryPreview[]`: list data; filtering (favorites, tags, search) is done in memory without requests.
- `detail: Entry | null`: currently opened entry (includes plaintext); discarded on close.
- `totp`: a 1-second poll runs only for entries with a TOTP secret.
- `view: 'vault' | 'health' | 'sync' | 'about'`: view switch; desktop uses a three-column layout, narrow screens a single column (detail slides in from the right).
- **i18n (0.8.0)**: `src/i18n/` provides `t()` with Chinese source strings as keys and an English dictionary (`en.core.ts`), `useLang()` subscription and `localeTag()`. Backend error messages are translated at the API boundary by `src/i18n/errors.ts`. The chosen language is stored in `localStorage` (`vaultine.lang`) and defaults to the system language.

When running the frontend alone (`npm run dev`), `isDesktop=false` and `api.ts` falls back to an in-memory mock so the UI can be developed without the desktop shell; the title bar shows "Demo mode · in-memory data" to avoid confusion with real encrypted storage.

## 4. Persistence and Consistency

`Vault::upsert / remove / toggle_favorite` → `save_with_summary()`:

1. `revision += 1`, `updated_at = now`;
2. Append a `Snapshot` record (up to 20 kept in-payload; full-file backups keep the latest 5);
3. Serialize header (plaintext JSON) and payload (JSON) → AEAD encrypt → write `*.vault.tmp` → copy over the real file.

On Windows `rename` cannot overwrite an existing file, so Vaultine uses "temp file + copy overwrite + delete temp file" to avoid destroying the original file if power is lost mid-write.

## 5. Differences from Mainstream Managers

| Dimension | KeePassXC | Bitwarden | Vaultine goal |
|---|---|---|---|
| Source of truth | Local kdbx | Cloud first | Local `.vault` is the only primary source |
| Sync | User-managed (conflicts overwrite easily) | Vendor cloud | Optional plugins; conflicts must be confirmed manually |
| UI | Traditional | Modern, enterprise-leaning | Modern dark theme + narrow-screen layout |
| Developer scenarios | Weak | Medium | SSH / API keys / TOTP as first-class citizens |

## 6. Roadmap

- **v0.1**: local encryption, CRUD, TOTP, health check, snapshots.
- **v0.2–v0.5**: password health, TOTP, import/export, WebDAV sync, Windows Hello, browser extension, snapshots v2, format v2.
- **v0.6–v0.7**: Git repository sync (GitCode, then GitHub) with sanitized repository documents.
- **v0.8**: bilingual UI (Simplified Chinese / English), English documentation and community files.
- **v1.0**: security audit, installer signing, full release quality gate.
