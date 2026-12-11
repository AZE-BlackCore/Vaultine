# Vaultine `.vault` 文件格式规范

> 格式版本 **2**（对应 `FORMAT_VERSION = 2`；仍可读 v1）｜ 实现：`crates/vault_core/src/vault.rs`

## 1. 字节布局

| 偏移 | 长度 | 字段 | 说明 |
|---|---|---|---|
| 0 | 4 | `magic` | 固定 ASCII `VLTN` |
| 4 | 1 | `version` | 格式版本，当前 `0x02`（v1 可读，读取后保存即升级） |
| 5 | 4 | `header_len` | u32 小端，头部 JSON 字节数 |
| 9 | `header_len` | `header` | UTF-8 JSON，见 §2 |
| 9+`header_len` | 余下 | `ciphertext` | `nonce(12) ‖ 密文 ‖ tag(16)` |

文件是**单文件、自包含**的：没有外部索引、没有旁路数据库，拷贝这一个文件即可迁移。

## 2. 头部结构（明文）

```json
{
  "format": "vaultine.vault",
  "version": 2,
  "kdf": { "m_cost": 65536, "t_cost": 3, "p": 4 },
  "salt": "Base64(16B 随机盐)",
  "cipher": "chacha20poly1305",
  "device_id": "写入端的 UUID",
  "revision": 7,
  "created_at": 1767225600,
  "updated_at": 1767312000,
  "note": ""
}
```

设计取舍：头部必须明文，否则解锁前读不到 KDF 参数与 salt（登录前无法派生密钥）。
明文代价是元信息可被观察（存在性、更新频率、revision），因此**不写入条目标题、账号、标签**。

## 3. 密钥派生

```text
DEK = Argon2id(
    password  = UTF-8(主密码),
    salt      = header.salt (16 B),
    m_cost    = 65536 KiB,   // 64 MiB
    t_cost    = 3,
    p         = 4,
    out_len   = 32 B
)
```

- 参数来自头部，**切换设备时按文件自带参数派生**，不写死客户端。
- 参数在 `validate()` 里有上下界（`m_cost ≤ 1 GiB`、`t_cost ≤ 32`、`p ≤ 64`），防止恶意文件用
  极端参数造成内存耗尽（DoS）。
- 每次 `change_password` 重新生成 salt 并整体重加密。

## 4. 加密

- 算法：`ChaCha20-Poly1305`（RFC 8439），96-bit 随机 nonce，每次写入重新生成。
- **AAD = 头部 JSON 原始字节**（从偏移 9 起的 `header_len` 字节）。
- 后果：改动头部任何字段（例如把 `revision` 从 7 改成 9、把 KDF 参数调低）都会导致认证失败，
  攻击者不能通过「降级 KDF 参数」做离线爆破加速，也不能伪造版本号。

## 5. 载荷结构（加密后）

```json
{
  "entries": [
    {
      "id": "uuid-v4",
      "title": "GitHub",
      "username": "dev@example.com",
      "password": "明文密码（仅存在于密文中）",
      "url": "github.com",
      "tags": ["开发"],
      "note": "",
      "totp_secret": "BASE32",
      "favorite": true,
      "created_at": 1767225600,
      "updated_at": 1767312000,
      "revision": 3
    }
  ],
  "snapshots": [
    { "id": "uuid", "time": 1767312000, "summary": "更新条目「GitHub」", "revision": 7 }
  ],
  "tombstones": [
    { "id": "uuid-v4", "title": "已删除的条目", "deleted_at": 1767312000 }
  ]
}
```

- `snapshots` 只保存**操作摘要**（谁在什么时候改了什么），不保存历史明文副本，
  目的是给未来的多设备同步提供冲突线索，同时控制文件体积（最多 20 条）。
- `tombstones`（v2 新增）是**删除墓碑**：删条目时记下 id、删除时的标题与时间。
  三方合并靠它把「删除」传播到另一端，否则另一端那份副本会把删掉的条目复活。
  不含任何口令内容；最多 500 条、保留一年，超出的按删除时间淘汰。
  字段为 `#[serde(default, skip_serializing_if = "Vec::is_empty")]`，所以 v1 文件读进来是空表、
  空表也不会写回文件。
- 未实现字段：`attachments`（证书 / 私钥文件内嵌）、`custom_fields`。

## 6. 兼容与演进

- 读出时接受 `1..=2`；写出永远是当前版本（v1 库打开后第一次保存即升级为 v2，头部 `version` 与文件前缀同时改）。
- 老客户端读到 v2 会以「不支持的格式版本」明确拒绝，而不是静默丢掉墓碑后照常保存——
  后者会让删除信息蒸发，两端再同步时被删条目会复活。
- 任何新增字段一律 `#[serde(default)]`，保证旧文件仍可反序列化。

## 7. 测试向量（单测覆盖）

| 用例 | 断言 |
|---|---|
| 创建 → 关闭 → 打开 → 解锁 | 条目数、标题一致 |
| 错误主密码 | `WrongPassword` |
| 篡改密文最后 1 字节 | 解密失败 |
| 篡改头部 `version`（等长改写） | 解密失败（AAD 生效） |
| 每次保存 | `revision` 严格递增 |
| 换主密码 | 旧密码失效、新密码可解、salt 变化 |
| 已存在文件再创建 | `AlreadyExists`，不覆盖 |