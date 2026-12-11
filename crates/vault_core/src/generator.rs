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

/* ------------------------------------------------------------------ */
/* 口令短语                                                            */
/* ------------------------------------------------------------------ */

/// 词表：800 个短、常见、拼写不易出错的英文词（全小写、只用 a–z）。
///
/// 800 个词约 9.6 bit/词：8 个词 ≈ 77 bit，10 个词 ≈ 96 bit，比同长度的随机密码更好念、更好记。
/// 采样用 16 位拒绝采样（800 不整除 65536，直接取模会让前 96 个词出现概率偏高）。
pub const WORDS: &[&str] = &[
    "acid", "acorn", "actor", "adobe", "after", "again", "agent", "agile",
    "alarm", "album", "alert", "alley", "almond", "alpha", "amber", "anchor",
    "ankle", "apple", "april", "arena", "argon", "argue", "arrow", "aspen",
    "atlas", "attic", "audio", "august", "autumn", "avenue", "awake", "bacon",
    "badge", "bagel", "baker", "balcony", "balloon", "bamboo", "banjo", "barrel",
    "basin", "basket", "battery", "beacon", "beam", "bean", "bear", "beard",
    "beaver", "bell", "bench", "berry", "bicycle", "birch", "biscuit", "bishop",
    "blanket", "blossom", "blue", "board", "boat", "bolt", "bonus", "book",
    "border", "bottle", "boulder", "box", "brave", "bread", "breeze", "brick",
    "bridge", "bright", "bronze", "brook", "broom", "brush", "bubble", "bucket",
    "budget", "buffalo", "bugle", "bundle", "bunny", "burger", "burrow", "butter",
    "button", "cabin", "cable", "cactus", "camel", "camera", "canal", "candle",
    "candy", "canoe", "canvas", "canyon", "carbon", "cargo", "carpet", "carrot",
    "castle", "cashew", "cedar", "cement", "census", "center", "cereal", "chain",
    "chair", "chalk", "charm", "cheese", "chef", "cherry", "chess", "chest",
    "chicken", "chime", "chin", "chisel", "chrome", "cider", "cinema", "circle",
    "citrus", "city", "clam", "clay", "clean", "clever", "cliff", "clock",
    "cloud", "clover", "coach", "coal", "coast", "cobalt", "cocoa", "coffee",
    "coin", "collar", "color", "comb", "comet", "compass", "cone", "copper",
    "coral", "cord", "cork", "corn", "cotton", "cougar", "courage", "cove",
    "coyote", "crane", "crate", "crayon", "cream", "creek", "cricket", "crisp",
    "crown", "crystal", "cube", "cup", "curtain", "curve", "cycle", "daisy",
    "dance", "dawn", "deer", "denim", "desert", "desk", "diamond", "diesel",
    "dinner", "dive", "dock", "dolphin", "domino", "donut", "door", "dove",
    "dragon", "drum", "duck", "dune", "dust", "eagle", "earth", "east",
    "echo", "eclipse", "edge", "eight", "elbow", "elder", "ember", "emerald",
    "engine", "enjoy", "epoch", "equal", "escape", "essay", "evening", "fabric",
    "falcon", "family", "fan", "farm", "feather", "fence", "fern", "fiber",
    "field", "fig", "finger", "fire", "fish", "flag", "flame", "flask",
    "flint", "flour", "flower", "flute", "focus", "fog", "forest", "fork",
    "fort", "fossil", "fountain", "fox", "frame", "fresh", "frost", "fruit",
    "gadget", "garden", "garlic", "gate", "gecko", "giant", "ginger", "glacier",
    "glass", "globe", "glove", "gold", "goose", "granite", "grape", "grass",
    "gravel", "green", "grill", "grove", "guitar", "gulf", "hammer", "harbor",
    "harp", "harvest", "hazel", "heart", "hedge", "helmet", "honey", "hook",
    "horizon", "horse", "hotel", "house", "humble", "ice", "igloo", "index",
    "indigo", "ink", "iron", "island", "ivory", "jacket", "jade", "jaguar",
    "jazz", "jelly", "jewel", "joker", "journal", "jungle", "junior", "kayak",
    "kettle", "key", "kidney", "kindle", "king", "kiwi", "knight", "knit",
    "koala", "label", "labor", "ladder", "lagoon", "lake", "lamp", "lance",
    "lantern", "lark", "laser", "laurel", "lava", "lawn", "layer", "leaf",
    "lemon", "lens", "level", "lilac", "lily", "lime", "linen", "lion",
    "lizard", "lobster", "lock", "logic", "loki", "lucky", "lunar", "lynx",
    "macro", "magic", "magnet", "maize", "mango", "maple", "marble", "march",
    "margin", "marina", "mask", "mason", "meadow", "medal", "melon", "mercury",
    "metal", "meter", "midnight", "milk", "mill", "mint", "mirror", "mocha",
    "model", "molar", "monkey", "month", "moon", "moss", "motor", "mountain",
    "mouse", "muffin", "mule", "museum", "music", "napkin", "narrow", "navy",
    "needle", "nebula", "nectar", "nest", "net", "newt", "nickel", "night",
    "noble", "noon", "north", "nova", "novel", "nurse", "nut", "oak",
    "oasis", "ocean", "office", "oil", "olive", "onion", "opal", "open",
    "opera", "orange", "orbit", "orchid", "order", "osprey", "otter", "oval",
    "oven", "owl", "oxide", "oyster", "pack", "paddle", "page", "palace",
    "palm", "panda", "panel", "paper", "parade", "parcel", "park", "parrot",
    "party", "pass", "path", "patio", "peach", "pearl", "pebble", "pecan",
    "pelican", "pen", "pencil", "pepper", "petal", "phase", "phone", "photo",
    "piano", "pickle", "pier", "pigeon", "pillar", "pilot", "pin", "pine",
    "piston", "pixel", "pizza", "place", "planet", "plank", "plant", "plasma",
    "plate", "plaza", "pledge", "plum", "pocket", "poem", "point", "polar",
    "pond", "pony", "poppy", "portal", "post", "potato", "powder", "power",
    "prairie", "press", "pride", "prime", "print", "prism", "prize", "probe",
    "prompt", "prune", "pulse", "pump", "pupil", "puppy", "purple", "puzzle",
    "pyramid", "quail", "quartz", "queen", "quill", "quilt", "quota", "rabbit",
    "radar", "radio", "raft", "rail", "rain", "rally", "ramp", "ranch",
    "raven", "razor", "ream", "reed", "reef", "relay", "ribbon", "rice",
    "ridge", "ring", "ripe", "river", "road", "roast", "robin", "rock",
    "rocket", "rodeo", "roof", "root", "rope", "rose", "route", "royal",
    "rubber", "ruby", "rug", "rule", "ruler", "runway", "rural", "rust",
    "saddle", "saffron", "sage", "sail", "salad", "salmon", "salt", "sample",
    "sand", "sapphire", "satin", "scale", "scarf", "scene", "school", "scout",
    "screen", "scribe", "sculpt", "seal", "season", "seat", "seed", "senior",
    "serpent", "servo", "seven", "shade", "shadow", "shark", "shelf", "shell",
    "shield", "shirt", "shoe", "shore", "shower", "shrimp", "silk", "silver",
    "simple", "siren", "sketch", "sky", "sled", "sleigh", "slide", "slope",
    "small", "smart", "smile", "smoke", "snail", "snake", "snow", "socket",
    "solar", "sonar", "song", "south", "space", "spark", "sparrow", "spin",
    "spiral", "spirit", "spoon", "sport", "spring", "spruce", "spy", "square",
    "squash", "stable", "stadium", "stage", "stamp", "star", "stark", "steam",
    "steel", "stem", "stone", "stork", "storm", "story", "stove", "straw",
    "stream", "street", "stump", "style", "sugar", "summer", "sun", "surf",
    "swan", "sweater", "sweet", "swift", "swing", "sword", "table", "taco",
    "tiger", "tile", "timber", "tin", "titan", "toast", "tobacco", "today",
    "token", "tomato", "tonic", "tool", "torch", "tower", "town", "track",
    "tractor", "trail", "train", "trap", "travel", "tray", "treat", "tree",
    "trek", "trend", "triangle", "tribe", "trim", "trio", "trip", "triton",
    "trophy", "trout", "truck", "trumpet", "trunk", "trust", "tube", "tulip",
    "tuna", "tundra", "tunnel", "turkey", "turtle", "twelve", "twig", "twin",
    "umbrella", "uncle", "universe", "upbeat", "urban", "usage", "usher", "valve",
    "van", "vanilla", "vector", "veil", "velvet", "vendor", "vent", "venus",
    "verb", "verge", "verse", "vessel", "veteran", "vicar", "video", "view",
    "vine", "vinyl", "viola", "violet", "viper", "vista", "volcano", "vivid",
    "vocal", "voltage", "vortex", "voyage", "wagon", "walnut", "walrus", "wand",
    "warp", "wasp", "watch", "water", "wave", "wax", "weasel", "weather",
    "weaver", "web", "wedge", "week", "weight", "well", "west", "whale",
    "wheat", "wheel", "whisk", "white", "wick", "widget", "width", "willow",
    "wind", "window", "wine", "wing", "winter", "wire", "wisdom", "wisely",
    "wolf", "wonder", "wood", "wool", "word", "world", "worm", "wrench",
    "wrist", "xenon", "yacht", "yard", "yarn", "year", "yeast", "yellow",
    "yeti", "yield", "yoga", "yonder", "young", "youth", "zebra", "zenith",
    "zephyr", "zero", "zinc", "zodiac", "zone", "zoo", "zoom", "zygote",
];

/// 口令短语规格。每词约 9.6 bit（见 [`WORDS`]），界面按这个口径显示强度。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhraseSpec {
    pub words: usize,
    pub separator: char,
}

pub const PHRASE_MIN_WORDS: usize = 4;
pub const PHRASE_MAX_WORDS: usize = 12;
pub const PHRASE_DEFAULT_WORDS: usize = 8;

impl Default for PhraseSpec {
    fn default() -> Self {
        Self { words: PHRASE_DEFAULT_WORDS, separator: '-' }
    }
}

impl PhraseSpec {
    pub fn clamped_words(&self) -> usize {
        self.words.clamp(PHRASE_MIN_WORDS, PHRASE_MAX_WORDS)
    }

    /// 熵估算：`words × log2(词表长度)`。
    pub fn bits(&self) -> u32 {
        let n = WORDS.len() as f64;
        (self.clamped_words() as f64 * n.log2()).round() as u32
    }
}

/// 生成 `correct horse battery staple` 式的口令短语。
///
/// 分隔符只允许 `-` `.` `_` ` ` 这几种：它们在任何站点都能通过，也不会像引号那样被表单转义。
pub fn generate_passphrase(spec: &PhraseSpec) -> Result<String, GenError> {
    let sep = match spec.separator {
        '-' | '.' | '_' | ' ' => spec.separator,
        _ => '-',
    };
    let words = spec.clamped_words();
    let n = WORDS.len() as u32;
    // 16 位拒绝采样：只接受 < limit 的值，保证 800 个词等概率
    let limit = u32::from(u16::MAX) - (u32::from(u16::MAX) % n);
    let mut out = String::with_capacity(words * 7);
    let mut picked = 0usize;
    while picked < words {
        let bytes = vault_crypto::random_bytes::<2>().map_err(|e| GenError::Rng(e.to_string()))?;
        let v = u32::from(u16::from_le_bytes(bytes));
        if v >= limit {
            continue;
        }
        if picked > 0 {
            out.push(sep);
        }
        out.push_str(WORDS[(v % n) as usize]);
        picked += 1;
    }
    Ok(out)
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
    fn word_list_is_clean_and_large_enough() {
        assert!(WORDS.len() >= 700, "词表只有 {} 个词", WORDS.len());
        for w in WORDS {
            assert!(!w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase()), "词表里有脏词：{w}");
        }
        // 重复会让某些词出现概率翻倍，熵估算也就不对了
        let mut seen = std::collections::HashSet::new();
        for w in WORDS {
            assert!(seen.insert(*w), "词表里有重复：{w}");
        }
    }

    #[test]
    fn passphrase_respects_word_count_and_separator() {
        for words in [4usize, 8, 12] {
            let p = generate_passphrase(&PhraseSpec { words, separator: '-' }).unwrap();
            assert_eq!(p.split('-').count(), words, "生成了 {p}");
            assert!(p.split('-').all(|w| WORDS.contains(&w)), "有词不在表里：{p}");
        }
        let spaced = generate_passphrase(&PhraseSpec { words: 6, separator: ' ' }).unwrap();
        assert_eq!(spaced.split(' ').count(), 6);
        assert!(!spaced.contains('-'));
    }

    #[test]
    fn passphrase_clamps_and_falls_back_on_bad_separator() {
        let p = generate_passphrase(&PhraseSpec { words: 1, separator: '-' }).unwrap();
        assert_eq!(p.split('-').count(), PHRASE_MIN_WORDS);
        let p = generate_passphrase(&PhraseSpec { words: 99, separator: '-' }).unwrap();
        assert_eq!(p.split('-').count(), PHRASE_MAX_WORDS);
        // 非白名单分隔符退回 '-'，而不是生成一个带奇怪字符的短语
        let p = generate_passphrase(&PhraseSpec { words: 4, separator: '"' }).unwrap();
        assert!(p.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
        // 熵估算：8 词约 77 bit
        let bits = PhraseSpec::default().bits();
        assert!((bits as i32 - 77).abs() <= 1, "bits={bits}");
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