//! Deterministic alias-dictionary and regex replacement rules for Chinese output.
//!
//! Supports three line formats (ignoring blank lines and `#` comments):
//! - Alias line: `canonical|alias1|alias2`
//! - Regex line: `pattern = replacement` (split on ` = `)
//! - Phonetic line: `~canonical` — see [`crate::zh_pipeline::phonetic`]

use log::warn;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const BUILTIN_DEFAULT_RULES: &[&str] = &[
    // Compound units first so shorter units never shadow longer ones.
    "吉赫兹 = GHz",
    "兆赫兹 = MHz",
    "千赫兹 = kHz",
    "赫兹 = Hz",
    "千瓦时 = kWh",
    "毫安时 = mAh",
    "千伏 = kV",
    "毫伏 = mV",
    "伏特 = V",
    "毫安 = mA",
    "微安 = uA",
    // Digit-gated engineering units (zero false positives in ordinary prose).
    r"(\d+(?:\.\d+)?)毫秒 = \1ms",
    r"(\d+(?:\.\d+)?)微秒 = \1us",
    r"(\d+(?:\.\d+)?)纳秒 = \1ns",
    r"(\d+(?:\.\d+)?)千瓦 = \1kW",
    r"(\d+(?:\.\d+)?)毫瓦 = \1mW",
    r"(\d+(?:\.\d+)?)千欧 = \1kΩ",
    r"(\d+(?:\.\d+)?)兆欧 = \1MΩ",
    r"(\d+(?:\.\d+)?)微法 = \1uF",
    r"(\d+(?:\.\d+)?)纳法 = \1nF",
    r"(\d+(?:\.\d+)?)皮法 = \1pF",
    // Spoken punctuation at utterance boundaries.
    "(^逗号[，。]?|[，。]?逗号$) = ，",
    "(^句号[，。]?|[，。]?句号$) = 。",
    "(^问号[，。？]?|[，。？]?问号$) = ？",
    "(^感叹号[，。！]?|[，。！]?感叹号$) = ！",
    "(^冒号[，。：]?|[，。：]?冒号$) = ：",
    "(^分号[，。；]?|[，。；]?分号$) = ；",
    // Collapse accidental punctuation clashes/duplicates left by ASR or spoken punctuation.
    "，([。！？]) = \\1",
    "，，+ = ，",
    "。。+ = 。",
];

/// Maximum characters accepted for a single custom rule line during validation.
pub const MAX_RULE_LINE_CHARS: usize = 200;

/// Classification of a single valid custom rule line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    Empty,
    Comment,
    Alias,
    Regex,
    Phonetic,
}

/// Structured validation error for a single rule line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleValidationError {
    pub line_number: usize,
    pub raw: String,
    pub reason: String,
}

/// Aggregate result of validating a custom hotword / rule file or list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleValidationReport {
    pub alias_count: usize,
    pub regex_count: usize,
    pub phonetic_count: usize,
    pub duplicate_count: usize,
    pub errors: Vec<RuleValidationError>,
}

impl RuleValidationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn valid_rule_count(&self) -> usize {
        self.alias_count + self.regex_count + self.phonetic_count
    }
}

/// Validates a single rule line using the same safety invariants as the CLI
/// import script (`scripts/handy_hotwords.py`) and Settings UI.
pub fn validate_rule_line(raw_line: &str) -> Result<RuleKind, String> {
    let line = raw_line.trim_start_matches('\u{feff}').trim();
    if line.is_empty() {
        return Ok(RuleKind::Empty);
    }
    if line.starts_with('#') {
        return Ok(RuleKind::Comment);
    }
    if line.chars().count() > MAX_RULE_LINE_CHARS {
        return Err(format!("line exceeds {MAX_RULE_LINE_CHARS} characters"));
    }
    if let Some(word) = line.strip_prefix('~') {
        let word = word.trim();
        if word.is_empty() {
            return Err("phonetic hotword needs a canonical word after '~'".to_string());
        }
        if crate::zh_pipeline::phonetic::PhoneticEntry::parse(word).is_none() {
            return Err(format!(
                "phonetic hotword '{word}' must be all Han and at least {} characters",
                crate::zh_pipeline::phonetic::MIN_PHONETIC_CHARS
            ));
        }
        return Ok(RuleKind::Phonetic);
    }
    if let Some((pattern, _replacement)) = split_regex_rule(line) {
        if pattern.is_empty() {
            return Err("regex rule has an empty pattern".to_string());
        }
        Regex::new(pattern).map_err(|err| format!("invalid regex '{pattern}': {err}"))?;
        return Ok(RuleKind::Regex);
    }
    if line.contains('|') {
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        if parts.len() < 2 || parts.iter().any(|p| p.is_empty()) {
            return Err("alias rule needs non-empty 'canonical|alias' segments".to_string());
        }
        let target = parts[0];
        let aliases = &parts[1..];
        if aliases.contains(&target) {
            return Err(format!("alias equals canonical term '{target}'"));
        }
        if let Some(risky) = aliases.iter().find(|a| a.contains(target) && **a != target) {
            return Err(format!(
                "alias '{risky}' contains canonical '{target}' and would delete text"
            ));
        }
        return Ok(RuleKind::Alias);
    }
    Err("rule must use 'canonical|alias', 'pattern = replacement', or '~canonical'".to_string())
}

/// Validates a sequence of rule lines (e.g. from `zh_hotwords.txt` or `zh_rules.txt`).
pub fn validate_rules<I, S>(lines: I) -> RuleValidationReport
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut report = RuleValidationReport::default();
    let mut seen = std::collections::HashSet::new();

    for (idx, raw) in lines.into_iter().enumerate() {
        let line_str = raw.as_ref();
        let cleaned = line_str.trim_start_matches('\u{feff}').trim();
        match validate_rule_line(line_str) {
            Ok(RuleKind::Empty | RuleKind::Comment) => {}
            Ok(kind) => {
                if !seen.insert(cleaned.to_string()) {
                    report.duplicate_count += 1;
                    continue;
                }
                match kind {
                    RuleKind::Alias => report.alias_count += 1,
                    RuleKind::Regex => report.regex_count += 1,
                    RuleKind::Phonetic => report.phonetic_count += 1,
                    RuleKind::Empty | RuleKind::Comment => {}
                }
            }
            Err(reason) => {
                report.errors.push(RuleValidationError {
                    line_number: idx + 1,
                    raw: cleaned.to_string(),
                    reason,
                });
            }
        }
    }

    report
}

#[derive(Clone, Debug, Default)]
pub struct CompiledRules {
    aliases: Vec<(String, String)>,
    regexes: Vec<(Regex, String)>,
    phonetic: Vec<crate::zh_pipeline::phonetic::PhoneticEntry>,
}

impl CompiledRules {
    pub fn compile<I, S>(lines: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut aliases: Vec<(String, String)> = Vec::new();
        let mut regexes: Vec<(Regex, String)> = Vec::new();
        let mut phonetic_lines: Vec<String> = Vec::new();

        for raw_line in lines {
            let line = raw_line.as_ref().trim_start_matches('\u{feff}').trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            if line.starts_with('~') {
                phonetic_lines.push(line.to_string());
            } else if let Some((pattern, replacement)) = split_regex_rule(line) {
                if pattern.is_empty() {
                    continue;
                }
                match Regex::new(pattern) {
                    Ok(re) => {
                        let norm_rep = normalize_replacement(replacement);
                        regexes.push((re, norm_rep));
                    }
                    Err(err) => {
                        warn!("Ignoring invalid zh_pipeline regex rule '{pattern}': {err}");
                    }
                }
            } else if line.contains('|') {
                let mut parts = line.split('|').map(str::trim).filter(|s| !s.is_empty());
                if let Some(target) = parts.next() {
                    for alias in parts {
                        if alias != target {
                            aliases.push((alias.to_string(), target.to_string()));
                        }
                    }
                }
            }
        }

        // Longest aliases first so a shorter alias cannot shadow a longer one.
        aliases.sort_by(|a, b| {
            b.0.chars()
                .count()
                .cmp(&a.0.chars().count())
                .then_with(|| b.0.len().cmp(&a.0.len()))
        });

        Self {
            aliases,
            regexes,
            phonetic: crate::zh_pipeline::phonetic::compile(phonetic_lines),
        }
    }

    pub fn apply(&self, text: &str) -> String {
        if text.is_empty()
            || (self.aliases.is_empty() && self.regexes.is_empty() && self.phonetic.is_empty())
        {
            return text.to_string();
        }

        let mut out = text.to_string();
        for (alias, target) in &self.aliases {
            if out.contains(alias.as_str()) {
                out = out.replace(alias.as_str(), target.as_str());
            }
        }
        // Phonetic before regex: a regex rule may still want to rewrite the
        // canonical word the phonetic pass produced.
        if !self.phonetic.is_empty() {
            out = crate::zh_pipeline::phonetic::apply(&self.phonetic, &out);
        }
        for (re, replacement) in &self.regexes {
            out = re.replace_all(&out, replacement.as_str()).into_owned();
        }
        out
    }
}

/// Splits a regex rule into its pattern and replacement.
///
/// A deletion rule may end at the `=` with nothing after it (`\/sil =`), so a
/// trailing `=` counts even though there is no space to split on. Without this
/// such a line has neither ` = ` nor `|`, and is silently dropped.
fn split_regex_rule(line: &str) -> Option<(&str, &str)> {
    if let Some((lhs, rhs)) = line.split_once(" = ") {
        return Some((lhs.trim(), rhs.trim()));
    }
    if let Some(lhs) = line.strip_suffix('=') {
        let lhs = lhs.trim_end();
        if !lhs.is_empty() {
            return Some((lhs, ""));
        }
    }
    None
}

/// Converts Python-style `\1`..`\9` group references to Rust `regex` `${1}`..`${9}`
/// and `\n` escapes to actual newlines.
fn normalize_replacement(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek().copied() {
                Some('n') => {
                    chars.next();
                    out.push('\n');
                }
                Some(d @ '1'..='9') => {
                    chars.next();
                    out.push_str(&format!("${{{d}}}"));
                }
                Some('\\') => {
                    chars.next();
                    out.push('\\');
                }
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn builtin_default_rules() -> &'static CompiledRules {
    static BUILTIN: Lazy<CompiledRules> =
        Lazy::new(|| CompiledRules::compile(BUILTIN_DEFAULT_RULES.iter().copied()));
    &BUILTIN
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

#[derive(Clone, Debug)]
struct CachedFileRules {
    stamp: FileStamp,
    rules: CompiledRules,
}

static FILE_CACHE: Lazy<Mutex<HashMap<PathBuf, CachedFileRules>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

fn load_cached_file(path: &Path) -> Option<CompiledRules> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let stamp = FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    };

    if let Ok(cache) = FILE_CACHE.lock() {
        if let Some(entry) = cache.get(path) {
            if entry.stamp == stamp {
                return Some(entry.rules.clone());
            }
        }
    }

    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(err) => {
            warn!(
                "Failed to read zh_pipeline rule file {}: {err}",
                path.display()
            );
            return None;
        }
    };
    let rules = CompiledRules::compile(content.trim_start_matches('\u{feff}').lines());

    if let Ok(mut cache) = FILE_CACHE.lock() {
        cache.insert(
            path.to_path_buf(),
            CachedFileRules {
                stamp,
                rules: rules.clone(),
            },
        );
    }

    Some(rules)
}

/// Applies built-in defaults, inline user rules from settings, and optional external
/// `<app_data_dir>/zh_hotwords.txt` and `<app_data_dir>/zh_rules.txt` files.
pub fn apply_all(text: &str, inline_rules: &[String], app_data_dir: Option<&Path>) -> String {
    let mut out = builtin_default_rules().apply(text);

    if !inline_rules.is_empty() {
        let compiled_inline = CompiledRules::compile(inline_rules);
        out = compiled_inline.apply(&out);
    }

    if let Some(dir) = app_data_dir {
        for filename in ["zh_hotwords.txt", "zh_rules.txt"] {
            let path = dir.join(filename);
            if let Some(file_rules) = load_cached_file(&path) {
                out = file_rules.apply(&out);
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_aliases_and_regex_rules() {
        let rules = CompiledRules::compile([
            "# comment",
            "   ",
            "高昌机电|高仓机电|高堡机电",
            r"(?i)\bK\s*3\s*(?:cloud|clown)\b = K3Cloud",
            "([A-Z])\\.([A-Z])\\.([A-Z]) = \\1\\2\\3",
            "([unclosed = invalid",
        ]);
        assert_eq!(
            rules.apply("高仓机电今天用 k 3 cloud"),
            "高昌机电今天用 K3Cloud"
        );
        assert_eq!(rules.apply("用 B.O.S 开发"), "用 BOS 开发");
    }

    #[test]
    fn longest_alias_wins_over_shorter_alias() {
        let rules = CompiledRules::compile(["知识库|纸库", "广州高昌机电|高昌|高仓"]);
        assert_eq!(rules.apply("写进纸库"), "写进知识库");
        assert_eq!(rules.apply("高仓"), "广州高昌机电");
    }

    #[test]
    fn builtin_defaults_convert_units_and_spoken_punctuation() {
        assert_eq!(
            builtin_default_rules().apply("5000毫安时，主频100赫兹，5伏特"),
            "5000mAh，主频100Hz，5V"
        );
        assert_eq!(builtin_default_rules().apply("你好句号"), "你好。");
        assert_eq!(
            builtin_default_rules().apply("请问为什么问号"),
            "请问为什么？"
        );
    }

    #[test]
    fn deletion_rules_may_end_at_the_equals_sign() {
        // A rule with nothing after `=` used to have neither " = " nor "|", so
        // the whole line was silently dropped and the marker never removed.
        let rules = CompiledRules::compile([r"\\?/sil =", r"\[breath\] ="]);
        assert_eq!(rules.apply("你好/sil世界"), "你好世界");
        assert_eq!(rules.apply(r"你好\/sil世界"), "你好世界");
        assert_eq!(rules.apply("你好[breath]世界"), "你好世界");
    }

    #[test]
    fn phonetic_lines_rewrite_near_homophones() {
        let rules = CompiledRules::compile(["~高昌机电"]);
        assert_eq!(rules.apply("高仓机电今天开会"), "高昌机电今天开会");
        // The canonical word itself is left alone.
        assert_eq!(rules.apply("高昌机电今天开会"), "高昌机电今天开会");
    }

    #[test]
    fn loads_external_hotwords_and_rules_from_dir() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("zh_hotwords.txt"), "# test\n知识库|纸库\n").unwrap();
        fs::write(
            dir.path().join("zh_rules.txt"),
            "AI|A角\n(?i)k3cloud = K3Cloud\n",
        )
        .unwrap();

        let res = apply_all("纸库里用A角写k3cloud", &[], Some(dir.path()));
        assert_eq!(res, "知识库里用AI写K3Cloud");
    }

    #[test]
    fn handles_utf8_bom_in_external_rule_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("zh_hotwords.txt"),
            "\u{feff}~微控制器\nSTM32|STM三二\n",
        )
        .unwrap();

        let res = apply_all("这块为控制器用的STM三二", &[], Some(dir.path()));
        assert_eq!(res, "这块微控制器用的STM32");
    }

    #[test]
    fn builtin_defaults_cover_engineering_units_and_punctuation_edges() {
        assert_eq!(
            builtin_default_rules().apply(
                "主频168兆赫兹，采样100千赫兹，延迟20毫秒，脉宽500微秒，电阻4.7千欧，电容100纳法，电流500毫安，电压3.3伏特"
            ),
            "主频168MHz，采样100kHz，延迟20ms，脉宽500us，电阻4.7kΩ，电容100nF，电流500mA，电压3.3V"
        );
        // Digit-gated units must not alter ordinary prose without a leading number.
        assert_eq!(
            builtin_default_rules().apply("等几毫秒再试，微法不要误改"),
            "等几毫秒再试，微法不要误改"
        );
        // Spoken punctuation and duplicate/clash cleanup.
        assert_eq!(builtin_default_rules().apply("太棒了感叹号"), "太棒了！");
        assert_eq!(builtin_default_rules().apply("配置如下冒号"), "配置如下：");
        assert_eq!(builtin_default_rules().apply("你好，句号"), "你好。");
        assert_eq!(
            builtin_default_rules().apply("测试，，完成。。"),
            "测试，完成。"
        );
        // Ellipsis must remain intact.
        assert_eq!(
            builtin_default_rules().apply("等等……好的..."),
            "等等……好的..."
        );
    }

    #[test]
    fn validate_rules_catches_risky_aliases_bad_regex_and_short_phonetics() {
        let report = validate_rules([
            "\u{feff}# header comment",
            "STM32|STM三二|思替M三二",
            "STM32|STM三二|思替M三二",
            "~微控制器",
            r"(?i)\bwebsocket\b = WebSocket",
            r"\[breath\] =",
            "CAN|CAN总线",
            "~短词",
            "([broken = x",
            "no separator here",
        ]);
        assert!(!report.is_valid());
        assert_eq!(report.alias_count, 1);
        assert_eq!(report.phonetic_count, 1);
        assert_eq!(report.regex_count, 2);
        assert_eq!(report.duplicate_count, 1);
        assert_eq!(report.valid_rule_count(), 4);
        assert_eq!(report.errors.len(), 4);
        assert_eq!(report.errors[0].line_number, 7);
        assert!(report.errors[0].reason.contains("would delete text"));
        assert_eq!(report.errors[1].line_number, 8);
        assert!(report.errors[1].reason.contains("at least 4"));
        assert_eq!(report.errors[2].line_number, 9);
        assert!(report.errors[2].reason.contains("invalid regex"));
        assert_eq!(report.errors[3].line_number, 10);
    }
}
