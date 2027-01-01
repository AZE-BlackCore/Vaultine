# Security Audit Record · Vaultine

> Audit started 2026-12-06 · Scope: `crates/vault_crypto`, `crates/vault_core`, `src-tauri` (IPC command layer and capability config), `src/` (sensitive data flow in the React frontend), packaged artifacts.
> Method: manual file-by-file review plus executable verification of key assumptions (Rust unit tests, PE header parsing, `std::fs::rename` overwrite behavior), not a checkbox exercise.
>
> English translation of [`docs/04-安全审计.md`](../04-安全审计.md). The Chinese document is the authoritative record; this translation covers the original 17 review rounds and adds a short note on 0.7–0.8 additions at the end.

## 1. Overall Conclusion

The cryptographic design holds up: Argon2id derivation + ChaCha20-Poly1305 AEAD + the entire header as AAD + 96-bit random nonce correctly block the attacks they are meant to stop (file tampering, header tampering, wrong password, nonce reuse), each covered by unit tests.

Findings were concentrated in **engineering outside cryptography**: clipboard, write atomicity, memory lifetime, session state and plaintext egress. Four rounds of fixes addressed 16 items (Section 3), including one explicit defect where the UI promised behavior the code did not implement, one that could corrupt the vault file, and one irreversible high-severity flaw (changing the master password while unlocked did not verify the old one); four later hardening items (single instance, locked key pages, Rust-side clipboard, export file constraints) were added afterwards.

Two residual items remain in Section 4: executables are not code-signed (requires purchasing a certificate), and privileged processes on the same machine can read the vault file (inherent boundary of a local password manager). Dependency scanning was promoted from a one-off run to the release gate `scripts/preflight.ps1`.

## 2. Verified as Done Right

| Check | Conclusion |
|---|---|
| KDF | Argon2id, m=64 MiB / t=3 / p=4, 16-byte salt from `getrandom`, parameters stored in the file header |
| AEAD | ChaCha20-Poly1305, fresh random 12-byte nonce per write, layout `nonce‖ct‖tag` |
| Header integrity | Entire header JSON is AAD; changing version / salt / revision fails decryption (unit-tested) |
| Tamper detection | Flipping the last ciphertext byte or modifying AAD returns an error (unit-tested) |
| Key lifetime | DEK and plaintext payload wrapped in `Zeroizing`, dropped immediately on `lock()` |
| Minimal exposure | List API returns only `EntryPreview` (no password field); passwords returned only when opening a single entry (asserted by unit test) |
| Overwrite protection | `Vault::create` fails if the file already exists; never overwrites |
| Path traversal | Vault path is fixed by the app to `%APPDATA%\io.vaultine.desktop\vaults\personal.vault`; the frontend cannot choose paths |
| IPC permissions | Only `core:default` + six window-control permissions; no fs / shell / http plugins |
| Frontend isolation | CSP `default-src 'self'`; `script-src 'self'`; no inline scripts, no `eval`, no remote resources |
| Binary hardening | PE `DllCharacteristics = 0x0160`: ASLR (DynamicBase) + HighEntropyVA + DEP (NX) enabled |
| Release build | `lto=true`, `codegen-units=1`, `strip=true`, `panic=abort` |
| Dependency versions | tauri 2.13.0 / wry 0.58.2 / chacha20poly1305 0.10.1 / argon2 0.5.3 / zeroize 1.9.2 |

## 3. Fixed Items

> Items 1–9 were fixed during the first audit; 10–14 in round two; 15 in round three; 16 in round four.

### 1. Clipboard passwords were never cleared (high; contradicted UI text)

The UI said "password copied, cleared in 60 seconds", but `copyToClipboard()` only called `navigator.clipboard.writeText` with no timer. Passwords stayed on the clipboard indefinitely, readable by clipboard history, IMEs and any polling program.

Fix: `clearAfterMs` in `src/format.ts` reads back the clipboard at expiry and clears only if the content is still the value written (so later user copies are not destroyed); when the clipboard cannot be read it falls back to unconditional clearing. Passwords and TOTP use 60 seconds; usernames (not secrets) are not cleared. Locking (manual or idle) clears the clipboard once more.

### 2. Saves were not atomic and could leave a corrupt vault (high)

Original: `fs::write(tmp)` → `fs::copy(tmp, path)` → delete tmp. `fs::copy` over an existing file is not atomic; a crash or power loss mid-copy leaves a truncated file, and a single-file vault with no external journal means total data loss. There was also no `sync`, so data was still in the page cache before rename.

Fix: `File::create` → `write_all` → `sync_all()` → `fs::rename(tmp, path)`. On Windows `std::fs::rename` uses `MoveFileEx` + `REPLACE_EXISTING` and atomically replaces a target in the same directory (verified separately: `rename-overwrite OK`). The old comment claiming Windows rename cannot overwrite was wrong.

### 3. Plaintext entry fields were not wiped and `Debug` printed passwords (medium)

`Entry` only derived `Debug`, so any `{:?}` (logs, panic messages, debug output) leaked passwords and TOTP secrets. Cloned entries were dropped without zeroing, leaving passwords on the heap.

Fix: hand-written `Debug` prints `<hidden>` for password / note / TOTP; `impl Drop for Entry` zeroizes `password`, `note`, `totp_secret`. New unit test `debug_output_redacts_secrets`.

### 4. No idle auto-lock (medium)

The vault stayed unlocked until the user clicked Lock.

Fix: `App.tsx` locks after 10 minutes idle (mousemove / mousedown / keydown / wheel / touchstart / focus), clearing list, detail and clipboard. (Later moved to the Rust backend in round 15.)

### 5. `change_password` intermediate state "new salt, old key" (medium)

Changing `header.salt` before deriving the new key left new salt + old key if derivation failed; the next save would encrypt with that combination and neither the old nor the new password could open the vault. Fix: derive the new key first, then update salt and key.

### 6. KDF parameter upper bound too permissive (low)

`m_cost` allowed up to 1 GiB, so a malicious `.vault` could force a 1 GiB allocation and hang low-memory machines. Lowered to 256 MiB (default 64 MiB unaffected).

### 7. TOTP `digits` not range-checked (low)

`10u32.pow(digits)` overflowed for `digits ≥ 10`: panic in debug, silent wrap in release. Fix: `hotp()` accepts only 1..=9, returning `None` otherwise. Unit test `digits_out_of_range_returns_none`.

### 8. CSP missing key directives (low)

Added `object-src 'none'`, `base-uri 'none'`, `frame-ancestors 'none'`, `form-action 'none'`.

### 9. New vault wrote to disk twice (low)

`create_vault` called `save()` again after `Vault::create`, jumping revision from 1 to 2. Removed.

### 10. No single-instance lock (medium; most realistic data-loss path)

Two processes each held a memory copy; the later save overwrote the earlier one entirely. Fix: `src-tauri/src/single_instance.rs` uses a Windows named mutex (`Local\Vaultine.SingleInstance`); a second instance restores and foregrounds the existing window and exits. No third-party dependency; the mutex is released when the process exits.

Foregrounding needed two fixes beyond a single `SetForegroundWindow`:

- **Borderless windows may have an empty Win32 title**: with `decorations:false`, `FindWindowW(null, title)` returns 0. Now a title lookup is tried first, then `EnumWindows` walks top-level windows and matches the process image via `GetWindowThreadProcessId` + `OpenProcess` + `QueryFullProcessImageNameW`.
- **Foreground lock policy silently refuses**: `SetForegroundWindow` only flashes the taskbar when the caller is not foreground. The main window calls `AllowSetForegroundWindow(ASFW_ANY)` on focus; the second instance additionally attaches thread input and finally falls back to `FlashWindowEx`.

Verified: minimizing then launching a second instance keeps one process, `IsIconic` turns False and the foreground process becomes `vaultine`.

### 11. Keys not locked into physical memory (medium-low)

`Zeroizing<[u8;32]>` only zeroes on drop and could be memcpy'd elsewhere. Fix: `LockedKey` in `crates/vault_core/src/secret.rs` stores the key in a fixed-address `Box<[u8;32]>`, calls `VirtualLock`, and on drop `VirtualUnlock` + `zeroize`. `Debug` prints `<hidden>`. Lock failure (quota) degrades gracefully.

### 12. Password strength model too optimistic (low)

Original scored only "length × pool", rating `P@ssw0rd!2026` as strong. Added leetspeak normalization (`@→a`, `0→o`, `$→s`), keyboard-walk / sequence detection (`qwertyuiop`, `abcd1234`, `1qaz2wsx`), a ~90-entry weak list with "stem + year/symbol suffix" rules, and a 0.6 discount for single character classes. Three unit tests cover these bypasses.

### 13. No unlock throttling (low)

After three consecutive failures, exponential backoff (1s → 2s → 4s …, capped at 30s) rejects without running Argon2; success resets the counter. This is in-process state and does not stop offline cracking — it only blocks scripted online guessing; offline cost is governed solely by Argon2 parameters.

### 14. Clipboard-clear fallback wiped user content (low, round two)

WebView2 often rejects `readText()`, so the JS fallback cleared unconditionally after 60 seconds and could erase something the user copied in the meantime. Fix: `src-tauri/src/clipboard.rs` moves write and expiry-clear into Rust (user32 clipboard API).

- Write with `SetClipboardData(CF_UNICODETEXT)`; retry up to 5 times briefly if the clipboard is busy.
- A background thread clears at expiry after reading back and comparing; only the exact value written is cleared.
- An incrementing generation counter ensures only the latest copy's timer acts.

Verified: writing `SECRET-TEST-123` (4s) empties the clipboard; copying other text immediately after preserves the user's content. The frontend falls back to JS only in browser demo mode or on IPC failure.

### 15. `change_password` did not verify the old password while unlocked (high, round three)

The original only called `unlock(old_password)` in the locked state. Anyone at an unlocked window could change the master password and permanently lock out the owner. Fix: in the unlocked branch, derive a key from the old password + current salt and compare **in constant time** (`ct_eq`) with the in-memory key:

```rust
let probe = derive_key(old_password, &salt, &self.header.kdf)
    .map_err(|_| VaultError::WrongPassword)?;
let current = self.key.as_ref().ok_or(VaultError::Locked)?.as_bytes();
if !ct_eq(&probe[..], &current[..]) {
    return Err(VaultError::WrongPassword);
}
```

Cost: one extra Argon2 (~0.5 s). On rejection nothing is written and the old password stays valid (unit test `change_password_requires_the_old_one_even_when_unlocked`).

### 16. Plaintext export files lacked constraints (medium, round four)

Export is the only path that deliberately creates plaintext on disk. Four controls:

- **No passwords by default**: `export_entries` defaults `include_secrets=false`, leaving `password` and `totp_secret` empty; enabling secrets shows a red warning.
- **Tightened ACL after export**: `restrict_file_acl` runs `icacls /inheritance:r /grant:r <current user>:F`, removing inherited `Everyone` / `Users` read access (does not stop administrators, does stop other standard users).
- **Import distrusts files**: existence check, 16 MB / 20,000-row limits, forced UTF-8; reject if the header lacks `title` and `password`; no automatic execution (no formulas/macros/external links).
- **Deduplicate by exact title + username, never overwrite**: worst case is a duplicate entry the user can delete; silently overwriting existing passwords is unacceptable.

### Regression Verification

- `cargo test -p vault_crypto -p vault_core -p vault_bridge`: all passing at every round (26 → 30 → 36 at the time; full workspace is 160 tests in 0.8.0)
- `tsc --noEmit` and `vite build` pass; release builds have zero warnings
- Single-instance, clipboard-clear and preflight gate verified manually
- Portable package rebuilt and `scripts/preflight.ps1` gate passed

## 4. Residual Risks

After the second round, everything fixable in code was fixed. Only two residual items remain:

| # | Level | Issue | Status and Notes |
|---|---|---|---|
| 1 | Medium | **Executables are not code-signed** | Unresolved: requires purchasing a code-signing certificate. What can be done is done: `scripts/preflight.ps1` checks `Get-AuthenticodeSignature` on every release, warns when unsigned and prints a `signtool` template; `release/SHA256SUMS.txt` lets users verify hashes. Filling in the pfx path later needs no code changes. |
| 2 | Low | **Privileged processes on the same machine can read the vault** | Inherent boundary, not fixable. Directory ACL is SYSTEM / Administrators / current user full control; an administrator-level malicious process can copy `.vault` for offline cracking. Only Argon2id parameters raise offline cost. Documented in the threat model (Section 5). |

Previously listed and now resolved:

| Original issue | Resolution |
|---|---|
| Dependency CVE scanning not routine | `scripts/preflight.ps1` runs `cargo audit` (workspace root, `--json` to file) and `npm audit` (explicit official registry) in the release gate; falls back to local `--no-fetch` cache with an explicit warning when advisory-db cannot be fetched; unmaintained warnings are checked with `cargo tree -i`. |
| Clipboard-clear fallback could wipe user content | Section 3 item 14: write and clear moved to Rust with content comparison. |

## 5. Threat Model Boundary

Protected against:

- Someone who obtains the `.vault` file but not the master password → offline cracking only, cost governed by Argon2id (64 MiB, t=3).
- Tampering with any byte (including header and revision) → AEAD verification fails and unlock is rejected.
- Ordinary processes under another Windows account reading the file on disk → ciphertext only.

Not protected against:

- Malicious processes running in the current user session (same privileges): can read process memory, log keystrokes, take screenshots, read the clipboard.
- Administrator / SYSTEM processes: can copy files or inject into processes.
- Cold-boot attacks and memory dumps.
- A weak master password (e.g. one seen in chat logs).
- Users keeping the vault unlocked for long periods (WebView2 may throttle background timers when hidden to tray; the backend idle lock mitigates this but users should lock manually when leaving).

## 6. Dependency Vulnerability Scan Results

```
cargo-audit 0.23.0  →  Crate: chrono 0.4.45  Warning: unmaintained (RUSTSEC-2026-0543)
npm audit --omit=dev →  0 vulnerabilities (7 production dependencies)
```

`chrono` is only flagged unmaintained, not a known exploitable vulnerability, and `cargo tree -i chrono --target all` shows it is not in the Windows x64 dependency graph. `npm audit` requires `--registry=https://registry.npmjs.org` because npmmirror does not implement the audit API.

## 7. Reproduction Commands

```powershell
# One-command release gate (versions / type-check / tests / zero-warning release / audit / signing / packaging)
pwsh -File scripts\preflight.ps1
pwsh -File scripts\preflight.ps1 -Pack

# Unit tests
$env:CARGO_TARGET_DIR='...\23-Vaultine\build-test\target'
cargo test -p vault_crypto -p vault_core -p vault_bridge -p vault_sync

# PE hardening flags: DllCharacteristics = 0x0160 → ASLR + HighEntropyVA + DEP
# Signature status
Get-AuthenticodeSignature .\build\target\release\vaultine.exe

# Vault directory ACL
(Get-Acl "$env:APPDATA\io.vaultine.desktop\vaults").Access

# Dependency vulnerabilities
cargo-audit audit --json                  # run at workspace root
npm audit --omit=dev --registry=https://registry.npmjs.org

# Browser bridge self-test (desktop must be running)
node scripts\bridge-selftest.mjs build-debug\target\debug\vaultine-bridge.exe '[{"id":"1","op":"ping"}]'
```

## 8. Hardening Checklist

| Area | Status |
|---|---|
| KDF / AEAD | Argon2id(64 MiB, 3, 4) + ChaCha20-Poly1305, header as AAD |
| Key memory | Fixed heap address + `VirtualLock` + zeroize on drop |
| Entry memory | `Drop` wipes password/note/TOTP secret; `Debug` redacts |
| Persistence | Temp file + `sync_all` + atomic `rename` |
| Session | Manual lock + 10-minute idle lock (Rust backend) + unlock failure throttling |
| Clipboard | Password/TOTP cleared after 60 s (Rust write + compare), cleared on lock |
| Process | Single instance (named mutex) |
| Tray | Close-to-tray by default (configurable); lock from tray zeroizes key in Rust first |
| Plaintext egress | Export excludes passwords by default; explicit toggle for secrets; `icacls` removes inherited Everyone read |
| Import | 8 MB (import files) / 20,000 rows limit, forced UTF-8, reject unknown headers, no overwrite |
| Browser bridge | Named pipe + random token; `fill` re-checks origin; 10 requests/minute per host; save requires desktop confirmation |
| Frontend | Tight CSP, no inline scripts, no fs/shell permissions |
| Binary | ASLR + HighEntropyVA + DEP, LTO + strip + panic=abort |
| Dependencies | `preflight.ps1` runs `cargo audit` / `npm audit` |

## 9. Browser Bridge Hardening (Round 6)

The passwords the extension can obtain are exactly those the desktop app is willing to give. Every bridge control therefore proves "the requester should receive this data".

| Risk | Control | Verified |
|---|---|---|
| Any site probing vault contents | `match` / `fill` require `url`; locked vault always returns `locked`; `status` hides titles while locked | `locked` / `unlocked:false, count:0` |
| Extension passes a foreign `entry_id` | `fill` / `totp` re-run matching against the entry's own URL; mismatch → `origin_mismatch` | GitHub id on gitlab.com → refused |
| Phishing lookalike (`github.com.evil.com`) | eTLD+1 via Public Suffix List, no substring matching | `matches:[]` |
| userinfo spoofing (`https://github.com@evil.com`) | Take host after the last `@` | Parsed as `evil.com`, no match |
| IP addresses mis-parsed by PSL | Check IP literal first; require exact host match | Unit-tested |
| `data:` / `file:` treated as domains | Reject values lacking a scheme or containing `:` / spaces / angle brackets | Unit-tested |
| Script brute-forcing passwords | 10 requests/minute per host, rate limit checked **before** validation | 11th → `rate_limited` |
| Other local users connecting to the pipe | Random 32-byte token at startup, written to a user-only file (`icacls`), constant-time comparison | Fake token → `bad_token` |
| Cross-origin iframes tricking fills | Manual fill `executeScript` without `allFrames`; autofill content scripts use `all_frames: false` and exit when `self !== top` | By design |
| Web pages silently adding entries | `save` only queues + emits and waits for desktop confirmation; 60-second timeout; one at a time | create / update / cancel paths |
| Popup closing interrupts saving | Save requests go through the service worker; popup blur does not matter | Forwarded by background |
| Arbitrary pages silently reading passwords | Autofill off by default; `chrome.storage.local` stores only "domain → true"; content scripts do nothing on unlisted domains | Code path verifiable |
| Autofill into a compromised page | **Not prevented**: once the password is in the DOM, page scripts can read it. Mitigations: off by default, per-site opt-in, top frame only, exact single match | Inherent limit, §9.3 |

### 9.2 Known Gaps

1. **Named pipe DACL not explicitly tightened**: `interprocess` uses the default security descriptor, so other local users can connect; token authentication blocks them (`bad_token`). Proper fix is an explicit DACL on `CreateNamedPipeW`, planned.
2. **Extension ID fixed at build time** (resolved later in round 15 via `manifest.key` and, for store builds, stripping `key` in `pack.ps1` so store IDs still need registering).

### 9.3 Accepted Boundaries

If the extension itself is compromised (malicious update, supply chain), it can call `fill` on any matching site. Mitigations: no credentials stored in the extension, autofill off by default with per-site allowlist, `fill` constrained by origin checks and rate limits. This is inherent to "a browser agent that can read passwords".

**Autofill widens this boundary**: with autofill on for a site, any page on that site receives the password without clicking the icon. In exchange the extension requests `host_permissions` for `http://*/*` and `https://*/*`. Default-off, top-frame-only, exact-match and silent-when-locked compensate, but the risk is real.

Allowing fill on `http` pages (a product decision) means a man-in-the-middle replacing the login form cannot be detected technically; the UI warns (red popup header, red save confirmation) but warnings are not protection.

## 10. WebDAV Sync Hardening (Round 8)

Two questions: what the server can see, and whether a tampered remote can harm the local machine.

### 10.1 Controls Implemented

| Risk | Control | Verified |
|---|---|---|
| Server or MITM reading passwords | Ciphertext only: upload raw `.vault` bytes, download written verbatim, never decrypted in transit | End-to-end step 3 byte-for-byte comparison |
| Server injecting a fake vault | Downloaded file header (`VLTN` + KDF params) validated first; invalid vault rejected, local file untouched | Step 9: plain text → rejected, local SHA unchanged |
| Download overwrite causing data loss | Old vault archived to `history\` before overwrite; write via tmp + `fsync` + atomic `rename` | Step 6: old vault present in history |
| Sync credentials on disk in plaintext | WebDAV password stored in `sync.secret` encrypted with DPAPI (`CryptProtectData`) bound to the current user; `sync.json` has no password | No plaintext in config files |
| Credentials returned to frontend | Commands return only `has_password` boolean; secret never crosses the Rust boundary | UI shows "saved" |
| Plaintext `http://` silently accepted | Non-https requires explicitly ticking "allow plaintext HTTP"; afterwards a persistent yellow badge is shown | Visible in screenshots |
| Remote deletion by disconnect | Disconnect only clears local config, **sends no delete request**; no DELETE method exists in code | Remote file still present after step 10 |
| Scheduled sync overwriting while locked | No unattended sync; network only on explicit "Sync now", URL and direction chosen by the user | Design choice |
| Old key left in memory after overwrite | After download the in-memory `Vault` is dropped (old key invalid for new file), `vault-replaced` emitted, UI returns to lock screen | End-to-end + screenshot |

### 10.2 Accepted Boundaries

- **Metadata visible to the server**: address, timing, file size, sync frequency. Hiding metadata would require Tor or padding — out of scope.
- **TLS uses system schannel**: a machine with a malicious root CA can MITM the transport, but only sees `.vault` ciphertext bytes.
- **Remote rollback attacks are not prevented**: someone with server access can put an old `.vault` back; the local side downloads it as "remote changed" without indicating how old it is. Preventing this needs a signed monotonic counter (future work).
- **DPAPI binds the current user**: same-user processes (including malicious admin-level processes) can decrypt `sync.secret`. The master password protects *file contents*, not the *machine environment*.
- **Plaintext HTTP is an explicit user choice**: the WebDAV app password (not the master password) and ciphertext then travel in cleartext; the UI marks it in yellow but does not block it.

### 9.4 Password Generation (Extension v1.3)

`op=generate` is the only read/write operation in the bridge that **does not require an unlocked vault**. Rationale:

| Risk | Handling |
|---|---|
| Unlock-free endpoint treated as "safe when locked" loophole | Reads no vault, touches no key or entry; returns fresh CSPRNG output — even spammed by a malicious page it yields nothing beyond local `crypto.getRandomValues` |
| Used as a free CSPRNG service | 60 requests/minute per origin; higher than fill's 10 because clicking "Regenerate" repeatedly is normal and cost is microseconds |
| Generation quota starving fill quota | Separate buckets (`gen:<host>` and `<host>`) |
| Extension inventing randomness (`Math.random`) | Not allowed. Randomness comes from desktop `BCryptGenRandom`; the only generator implementation is `vault_core::generator` |
| Password cached in the extension | Not cached; Regenerate requests again; copy uses `navigator.clipboard` directly, never `chrome.storage` |
| Overwriting a typed password | Only empty password fields are filled; if all non-empty returns `already_filled` |

**Boundary**: once a generated password is filled into a page it is exposed to the DOM exactly like a manually filled password; being new does not lower the risk.

## 11. Windows Hello Unlock Security Assessment (Round 10)

### 11.1 Design Strengths

- **No re-derivation of keys**: Hello unlock uses `Vault::open_with_key`, decrypting with the file key recovered via DPAPI. It skips Argon2's seconds without weakening KDF parameters.
- **Verify the human first, then decrypt material**: order is Hello verification → DPAPI decrypt → validation → open vault.
- **Triple binding**: material records `salt` + `vault` path + version; any mismatch yields `stale`, falling back to the master password.
- **Wrong key must fail**: `open_with_key` fails AEAD decryption instead of returning an empty vault (unit-tested), preventing silent overwrite of user data.
- **Key only returned when unlocked**: `key_copy` returns `Locked` rather than zeros when locked (unit-tested).
- **Off by default, enabled after master-password verification**.
- **Shared DPAPI implementation** with WebDAV password (`dpapi.rs`), single `CryptProtectData` call site; `icacls` removes inherited permissions.

### 11.2 Accepted Boundaries

**Hello stops someone sitting at this PC, not malware inside your account.**

DPAPI's master key derives from the Windows account credential; any process in the same account can call `CryptUnprotectData` and decrypt `hello.secret`, bypassing the Hello prompt. Therefore:

- Against same-user malware the Hello protection is effectively zero; only OS-level isolation of user interaction helps, which is outside this product.
- Lost device + weak Windows account password is a real risk: break Windows login, then decrypt DPAPI.
- The master password is never stored in the material (that would hand the root key to DPAPI), and changing the master password invalidates it.

### 11.3 Relationship to Existing Defenses

| Attack surface | Defense |
|---|---|
| File copied away (offline) | Unchanged: Argon2id + ChaCha20-Poly1305 bound to the master password |
| Other Windows accounts on the same PC | DPAPI account binding + `icacls` |
| Someone sitting at the PC | Hello (added this round) |
| Same-account malware | **No new defense**; the master password cannot stop keyloggers either |
| Web scripts | Unchanged: bridge token + named pipe + per-request authorization; Hello is not exposed to the bridge |

### 11.4 Cannot Create a Vault (Hard Constraint)

Hello is a shortcut to an existing vault, never a way to create one — explicitly rejected in code:

- `hello_status` uses `is_configured()`, returns `false` if the vault file does not exist, so the lock screen hides the button.
- `hello_enable` / `hello_unlock` check `Vault::exists` first and return `no_vault`; `hello_unlock` does not even show the system dialog.
- A new vault key must derive from the master password via Argon2id; Hello material is only an encrypted copy of an existing key.

Security implication: an attacker without the master password cannot plant a vault on the victim's machine via Hello.

### 11.5 Remaining

- `hello.secret` and `sync.secret` share `data_dir`, secured via `icacls`; full "read-only attribute + directory ACL" hardening is not done.
- Material `created_at` is recorded but not displayed; no expiry policy.

## 12. Password Health Check Privacy and False Positives (Round 11)

### 12.1 The Only Networked Check

Breach checking is the only outbound request besides WebDAV sync:

- Only the first 5 hex characters of the SHA-1 digest are sent (k-anonymity); neither the password nor full digest leaves the device.
- Only triggered by an explicit button; no background polling, no automatic run on unlock.
- Only `https://api.pwnedpasswords.com`; no user-controlled URL.
- Failures are reported honestly — a connection failure is never shown as "no breach found".

Privacy note: the server cannot see passwords, but query timing, source IP and count are visible; highly sensitive users should treat the check as optional.

### 12.2 Offline Heuristic Limitations

- The built-in dictionary is a few hundred common passwords; long-tail weak passwords are missed, and entropy estimates underrate passphrases and personalized sentences.
- Similar-password grouping strips trailing digits/symbols, so `github2024` and `github-prod` may be grouped — intentionally conservative.
- Plain-HTTP checks inspect only the URL stored in the entry, not later redirects.
- The score is a relative indicator of how far the vault is from best practice, not a measure of absolute security.

### 12.3 Relationship to Existing Defenses

| Concern | Conclusion |
|---|---|
| Does the plaintext password leak? | No. Digest computed locally, only 5 characters sent |
| Does it add a persistent listener? | No. One-shot request, no long-lived connection |
| Does it widen the attack surface? | Only one outbound HTTPS call, callable after unlock |
| Could results mislead users? | UI explicitly labels it heuristic and shows the criteria |

## 13. Native Host Registration (Round 13)

### 13.1 Boundary Moved into the GUI

Selecting which extension may talk to the bridge used to require a terminal script; it is now a settings button, putting registry write access behind a GUI control. The boundary is unchanged, but note:

- Target is fixed: `HKCU\...\NativeMessagingHosts\io.vaultine.bridge`; HKLM and other keys are never touched.
- `allowed_origins` contains only the user-entered IDs (up to three, overwritten, never appended), so old IDs do not accumulate.
- Manifest `path` is never user input; only "next to the main program" or "install directory" candidates; fail rather than write if not found.

### 13.2 Why Up to Three (Round 14)

Three browsers share one manifest, one bridge and one desktop process, so a set of IDs is natural. Relaxing to three required tightening elsewhere:

- **Limit 3**: one per Chromium browser; no limit would let the UI widen the allowed surface arbitrarily.
- **Still overwrite semantics**: re-registering without an ID removes its origin; the extension immediately loses access.

Having three allowed IDs only affects "who may ask"; every allowed extension still faces named-pipe token auth, domain matching and explicit user click, and cannot read the vault file.

### 13.3 What It Does Not Relax

Registration only lets an extension invoke the bridge. Passwords remain gated by the desktop app: token auth, domain/entry matching and a user click. Conversely, anything able to write HKCU could already modify this registration, so the GUI adds no attack surface; it removes the error-prone manual copying of a 32-character ID.

### 13.4 Revocation and Residue

"Unregister" deletes the three root keys and the manifest. The installer now also cleans them up via an NSIS hook on uninstall, so unregistering before uninstalling is no longer required. Portable zip users have no uninstaller and must click Unregister manually.

## 14. Scheduled Sync, Backend Idle Lock and Fixed Extension ID (Round 15)

### 14.1 Idle Lock Moved to the Backend

Previously idle auto-lock was a frontend `setTimeout`; with the window hidden in the tray WebView2 throttles timers, possibly by tens of minutes. Timing now lives in Rust: the frontend reports activity at most every 10 seconds, the backend checks every 20 seconds (`IDLE_LOCK = 600s`) and calls `v.lock()` on timeout.

Security improves: key lifetime no longer depends on renderer scheduling. Two trade-offs (documented in README): lock can be up to ~20 s late; a killed process simply loses the in-memory key (no persisted "locked" state needed).

`touch_activity` is idempotent and returns no data; even a malicious page reaching it only delays locking, equivalent to moving the mouse.

### 14.2 Uninstall Cleans Native Host Registration

NSIS `installerHooks` on `PREUNINSTALL` delete the three HKCU root keys, the manifest and its directory. Keys are fixed, no wildcards, no HKLM, and other Chromium forks' registrations are untouched.

### 14.3 Fixed Extension ID

`extension/manifest.json` includes `key` (Base64 DER of a 2048-bit RSA public key), so the browser derives the constant ID `idpikjolgodadenagichknphpbffkkhp`.

Security note: **`key` is a public key, not a private key or a signature**. It provides no integrity or provenance; anyone can copy it into their own extension and claim to be Vaultine. A fixed ID only solves "register once"; `allowed_origins` still checks only this copyable ID, and the real defenses remain the named-pipe token and user confirmation. For store packages `pack.ps1` strips `key` (Edge Add-ons rejects it), so store installs get a store-assigned ID.

### 14.4 Scheduled Auto-Sync

Sync only moves ciphertext, so running while locked needs no resident key: the background thread reads only config and file bytes. Three deliberate limits:

- Intervals limited to 0/15/30/60 minutes (`AUTO_MINUTES_CHOICES`), preventing the server being polled aggressively;
- **Conflicts are never retried automatically**: "both sides changed" sets `auto_paused` and notifies until the user syncs manually or changes settings;
- After downloading over the local vault, `vault-replaced` clears the old key and returns to the lock screen.

## 15. Custom Window Buttons (Round 16)

The three buttons simply forward `minimize / toggleMaximize / close`; no new attack surface. Two boundaries worth recording:

### 15.1 Debug Single-Instance Escape Hatch

A `#[cfg(debug_assertions)]` branch skips the mutex when `VAULTINE_NO_SINGLE_INSTANCE` is set. Release builds do not contain the branch at all, so release second instances are still blocked. Only debug builds locally launched with that variable are affected — already within the local-code-execution premise.

### 15.2 Close Button Label and Behavior Must Match

The close button's `title` follows the close-to-tray preference ("Close to tray" vs "Close and quit"). Actual behavior is decided by Rust `tray::close_to_tray()`; both read the same localStorage key. This avoids "says quit but hides to tray", which for a password manager is worse than not closing.

### 15.3 Unchanged Boundaries

`core:window:allow-unminimize` was added to capabilities; applies only to the `main` window and involves no data. Other window permissions (drag, minimize, toggle maximize, close) follow the previous allowlist; `set_position` / `set_size` and similar remain closed.

## 16. Importing Third-Party Exports (Round 17)

Import is the **only entry point for external data into the encrypted vault** and the thinnest trust boundary: files come from other products, are untrusted, and naturally contain plaintext passwords. This round extended it to Bitwarden JSON.

### 16.1 Read Files Only, Execute Nothing

Parsing uses `serde_json` (pure data, no macros/formulas/scripts) and a hand-written RFC 4180 CSV state machine; no content-triggered mechanisms and no new network requests. Files must exist, are limited to 16 MB and forced UTF-8; unknown formats are rejected outright.

### 16.2 Encrypted Exports Rejected, Not Decrypted

Decrypting Bitwarden's encrypted JSON would require embedding someone else's key-derivation logic and accepting their ciphertext format, for convenience already available via plaintext export, at the cost of more parsing attack surface. The app returns an actionable message: export an unencrypted copy instead.

### 16.3 Data Is Only Added, Never Modified

Deduplication is exact title + username; hits are skipped and existing entries are **never overwritten**. Import happens via `Vault::import_entries` in one batch save; failure leaves no partial data.

### 16.4 Non-Login Data Not Put in Password Fields

Card numbers and identity-document fields have no structured fields and end up in notes (card numbers excepted: stored in the password field so they are masked in lists and require confirmation to copy). This is a visibility choice: notes expand by default in details, passwords are hidden by default.

### 16.5 Timestamps Preserved

Import keeps `revisionDate`, so "not changed for a year" takes effect immediately rather than resetting to "just updated".

## Update Note (0.7.0 – 0.8.0)

- **Git repository sync (0.7.0)**: only the encrypted `.vault` bytes are committed to an HTTPS repository; tokens are DPAPI-encrypted and injected into `git` request headers transiently, never written into `.git/config` or returned to the UI; repository `README.md` / `CHANGELOG.md` are sanitized (masked device ID, UTC timestamps, no paths/usernames/hostnames/emails/tokens). See README for details.
- **Bilingual UI and backend error translation (0.8.0)**: Rust commands still return Chinese source messages; `src/i18n/errors.ts` translates them at the API boundary in English mode. **Translations are UI-only** — they do not change error codes, control flow, logging, or any security boundary; unrecognized messages pass through unchanged so they are never silently swallowed. The extension translates bridge errors in `extension/i18n.js` the same way.
- Residual risks unchanged: unsigned executables; same-user/admin malware; no protection against remote rollback; metadata visible to sync servers.
