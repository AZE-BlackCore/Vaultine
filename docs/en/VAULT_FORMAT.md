# Vaultine `.vault` File Format Specification

> Format version **2** (`FORMAT_VERSION = 2`; v1 is still readable) · Implementation: `crates/vault_core/src/vault.rs`
>
> English translation of [`docs/02-Vault文件格式规范.md`](../02-Vault文件格式规范.md).

## 1. Byte Layout

| Offset | Length | Field | Notes |
|---|---|---|---|
| 0 | 4 | `magic` | Fixed ASCII `VLTN` |
| 4 | 1 | `version` | Format version, currently `0x02` (v1 readable; saving upgrades it) |
| 5 | 4 | `header_len` | u32 little-endian, byte length of the header JSON |
| 9 | `header_len` | `header` | UTF-8 JSON, see §2 |
| 9+`header_len` | remainder | `ciphertext` | `nonce(12) ‖ ciphertext ‖ tag(16)` |

The vault is a **single self-contained file**: no external index, no side database. Copying this one file is a complete backup and migration.

## 2. Header Structure (plaintext)

```json
{
  "format": "vaultine.vault",
  "version": 2,
  "kdf": { "m_cost": 65536, "t_cost": 3, "p": 4 },
  "salt": "Base64(16B random salt)",
  "cipher": "chacha20poly1305",
  "device_id": "UUID of the writer",
  "revision": 7,
  "created_at": 1767225600,
  "updated_at": 1767312000,
  "note": ""
}
```

Design trade-off: the header must be plaintext, otherwise the KDF parameters and salt cannot be read before unlocking. The cost is that metadata is observable (existence, update frequency, revision), so **entry titles, usernames and tags are never written into the header**.

## 3. Key Derivation

```text
DEK = Argon2id(
    password  = UTF-8(master password),
    salt      = header.salt (16 B),
    m_cost    = 65536 KiB,   // 64 MiB
    t_cost    = 3,
    p         = 4,
    out_len   = 32 B
)
```

- Parameters come from the header; **another device derives using the file's own parameters**, nothing is hard-coded in the client.
- `validate()` enforces bounds on the parameters (`m_cost ≤ 1 GiB`, `t_cost ≤ 32`, `p ≤ 64`) so a malicious file cannot cause memory exhaustion (DoS) with extreme parameters.
- Every `change_password` regenerates the salt and re-encrypts the whole vault.

## 4. Encryption

- Algorithm: `ChaCha20-Poly1305` (RFC 8439), 96-bit random nonce, regenerated on every write.
- **AAD = raw header JSON bytes** (the `header_len` bytes starting at offset 9).
- Consequence: changing any header field (e.g. `revision` from 7 to 9, or lowering KDF parameters) fails authentication. An attacker cannot speed up offline cracking by "downgrading KDF parameters" and cannot forge the version number.

## 5. Payload Structure (encrypted)

```json
{
  "entries": [
    {
      "id": "uuid-v4",
      "title": "GitHub",
      "username": "dev@example.com",
      "password": "plaintext password (only exists inside the ciphertext)",
      "url": "github.com",
      "tags": ["dev"],
      "note": "",
      "totp_secret": "BASE32",
      "favorite": true,
      "created_at": 1767225600,
      "updated_at": 1767312000,
      "revision": 3
    }
  ],
  "snapshots": [
    { "id": "uuid", "time": 1767312000, "summary": "Updated entry \"GitHub\"", "revision": 7 }
  ],
  "tombstones": [
    { "id": "uuid-v4", "title": "deleted entry", "deleted_at": 1767312000 }
  ]
}
```

- `snapshots` stores only **operation summaries** (who changed what and when), not historical plaintext copies, to provide conflict hints for future multi-device sync while keeping the file small (up to 20 records).
- `tombstones` (new in v2) are **delete tombstones**: deleting an entry records its id, title at deletion and timestamp. Three-way merge uses them to propagate deletion to the other side; otherwise a copy on the other side would resurrect the deleted entry. They contain no secret material; up to 500 records, kept for one year, oldest deletions evicted first. Fields use `#[serde(default, skip_serializing_if = "Vec::is_empty")]`, so v1 files load with an empty list and an empty list is not written back.
- Not implemented: `attachments` (embedded certificate / private key files), `custom_fields`.

## 6. Compatibility and Evolution

- Reading accepts `1..=2`; writing always uses the current version (a v1 vault is upgraded to v2 on its first save — both the `version` header field and the file prefix change).
- Old clients explicitly reject a v2 vault with "unsupported format version" instead of silently dropping tombstones and saving — the latter would lose deletion information and resurrect deleted entries on the next sync.
- Any new field must use `#[serde(default)]` so old files remain deserializable.

## 7. Test Vectors (unit-test coverage)

| Case | Assertion |
|---|---|
| Create → close → open → unlock | Entry count and titles match |
| Wrong master password | `WrongPassword` |
| Flip the last byte of the ciphertext | Decryption fails |
| Tamper header `version` (same-length edit) | Decryption fails (AAD works) |
| Every save | `revision` strictly increases |
| Change master password | Old password fails, new password works, salt changes |
| Create over an existing file | `AlreadyExists`, file not overwritten |
