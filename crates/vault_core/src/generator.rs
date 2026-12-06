//! 密码生成：桌面端与浏览器扩展共用同一份实现。
//!
//! 为什么不让扩展自己写一份 JS 生成器：两处生成的密码必须是同一种口径——同样的长度范围、
//! 同样的可用字符、同样的采样方式。否则用户在扩展里生成一个、在桌面端生成一个，
//! 会得到强度不一致的两个东西，而「哪个更强」这件事没人能凭眼睛判断。
//!
//! 字符集刻意去掉了易混字符（`I` `O` `l` `0` `1`）：密码常要人眼抄到别的设备上。
//! 采样用拒绝采样而不是 `v % n`：池长不整除 2^32 时，取模会让前几个字符出现概率偏高。

use thiserror::Error;

/// 大写：去掉 `I` `O`。
pub const UPPER: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";
/// 小写：去掉 `l`。
pub const LOWER: &str = "abcdefghijkmnopqrstuvwxyz";
/// 数字：去掉 `0` `1`。
pub const DIGITS: &str = "23456789";
/// 符号：只用在绝大多数网站上都能通过的 ASCII 标点，避开引号与反斜杠（常被表单转义）。
pub const SYMBOLS: &str = "!@#$%^&*()-_=+[]{}:,.?";

/// 长度下限。低于 8 位在今天的站点上基本会被拒，也谈不上强度。
pub const MIN_LEN: usize = 8;
/// 长度上限。再长没有实际收益，反而会撞上某些站点的长度限制。
pub const MAX_LEN: usize = 128;

/// 默认值：20 位、四类字符全开，约 126 bit。桌面端与扩展都用这一份，改这里两边同时生效。
pub const DEFAULT_LEN: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenSpec {
    pub length: usize,
    pub upper: bool,
    pub lower: bool,
    pub digits: bool,
    pub symbols: bool,
}

impl Default for GenSpec {
    fn default() -> Self {
        Self { length: DEFAULT_LEN, upper: true, lower: true, digits: true, symbols: true }
    }
}

impl GenSpec {
    /// 实际参与采样的字符池。四类全关时回退到小写——生成一个空密码没有意义，
    /// 但也不该报错打断用户，静默给一个最保守的结果更符合预期。
    pub fn pool(&self) -> String {
        let mut pool = String::new();
        if self.upper {
            pool.push_str(UPPER);
        }
        if self.lower {
            pool.push_str(LOWER);
        }
        if self.digits {
            pool.push_str(DIGITS);
        }
        if self.symbols {
            pool.push_str(SYMBOLS);
        }
        if pool.is_empty() {
            pool.push_str(LOWER);
        }
        pool
    }

    pub fn pool_len(&self) -> usize {
        self.pool().chars().count()
    }

    /// 实际使用的长度（已按上下限夹紧）。界面显示与生成结果都该用这个值，
    /// 否则用户输入 200 时界面写 200、密码却是 128 位。
    pub fn clamped_len(&self) -> usize {
        self.length.clamp(MIN_LEN, MAX_LEN)
    }

    /// 熵的估算：`length × log2(pool)`。这只是均匀随机下的理论上界，
    /// 不考虑站点侧的其他限制，用来给用户一个「大概多强」的相对参考。
    pub fn bits(&self) -> f64 {
        let n = self.pool_len() as f64;
        self.clamped_len() as f64 * n.log2()
    }
}

#[derive(Debug, Error)]
pub enum GenError {
    #[error("取随机数失败：{0}")]
    Rng(String),
}

/// 生成一个密码。随机源是 `vault_crypto::random_bytes`（Windows 上走 `BCryptGenRandom`）。
pub fn generate(spec: &GenSpec) -> Result<String, GenError> {
    let pool = spec.pool();
    let chars: Vec<char> = pool.chars().collect();
    let n = chars.len() as u32;
    // 拒绝采样：只接受 < limit 的 32 位值，保证每个字符等概率
    let limit = u32::MAX - (u32::MAX % n);
    let len = spec.clamped_len();

    let mut out = String::with_capacity(len * 2);
    while out.chars().count() < len {
        let bytes = vault_crypto::random_bytes::<4>().map_err(|e| GenError::Rng(e.to_string()))?;
        let v = u32::from_le_bytes(bytes);
        if v >= limit {
            continue;
        }
        out.push(chars[(v % n) as usize]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(length: usize, upper: bool, lower: bool, digits: bool, symbols: bool) -> GenSpec {
        GenSpec { length, upper, lower, digits, symbols }
    }

    #[test]
    fn default_spec_is_twenty_and_all_classes() {
        let s = GenSpec::default();
        assert_eq!(s.clamped_len(), 20);
        // 24 大写 + 25 小写 + 8 数字 + 22 符号
        assert_eq!(s.pool_len(), 79);
        // 20 × log2(79) ≈ 126.1
        assert!((s.bits() - 126.1).abs() < 1.0, "bits={}", s.bits());
    }

    #[test]
    fn length_is_respected() {
        for len in [8usize, 12, 20, 64, 128] {
            let p = generate(&spec(len, true, true, true, true)).unwrap();
            assert_eq!(p.chars().count(), len, "长度 {len} 时生成了 {}", p.chars().count());
        }
    }

    #[test]
    fn length_is_clamped_not_rejected() {
        let p = generate(&spec(4, true, true, true, true)).unwrap();
        assert_eq!(p.chars().count(), MIN_LEN);
        let p = generate(&spec(1000, true, true, true, true)).unwrap();
        assert_eq!(p.chars().count(), MAX_LEN);
        assert_eq!(spec(1000, true, true, true, true).clamped_len(), MAX_LEN);
    }

    #[test]
    fn only_digits_gives_digits() {
        let p = generate(&spec(32, false, false, true, false)).unwrap();
        assert!(p.chars().all(|c| DIGITS.contains(c)), "生成了 {p}");
    }

    #[test]
    fn only_symbols_gives_symbols() {
        let p = generate(&spec(32, false, false, false, true)).unwrap();
        assert!(p.chars().all(|c| SYMBOLS.contains(c)), "生成了 {p}");
    }

    #[test]
    fn empty_pool_falls_back_to_lower() {
        let s = spec(16, false, false, false, false);
        assert_eq!(s.pool(), LOWER);
        let p = generate(&s).unwrap();
        assert!(p.chars().all(|c| LOWER.contains(c)), "生成了 {p}");
    }

    #[test]
    fn ambiguous_characters_never_appear() {
        // I O l 0 1 会让人抄错，任何配置下都不该出现
        let p = generate(&spec(200, true, true, true, true)).unwrap();
        for bad in ['I', 'O', 'l', '0', '1'] {
            assert!(!p.contains(bad), "生成了 {p}，含易混字符 {bad}");
        }
    }

    #[test]
    fn two_calls_differ() {
        let a = generate(&GenSpec::default()).unwrap();
        let b = generate(&GenSpec::default()).unwrap();
        assert_ne!(a, b, "连续两次生成了同一个密码：{a}");
    }

    #[test]
    fn every_class_appears_across_many_draws() {
        // 单次生成不保证每类都出现（那会降低熵），但连续生成应当都能覆盖到
        let mut joined = String::new();
        for _ in 0..40 {
            joined.push_str(&generate(&GenSpec::default()).unwrap());
        }
        assert!(joined.chars().any(|c| UPPER.contains(c)), "40 次没见过大写");
        assert!(joined.chars().any(|c| LOWER.contains(c)), "40 次没见过小写");
        assert!(joined.chars().any(|c| DIGITS.contains(c)), "40 次没见过数字");
        assert!(joined.chars().any(|c| SYMBOLS.contains(c)), "40 次没见过符号");
    }
}