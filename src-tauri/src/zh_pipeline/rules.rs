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
    "毫安时 = mAh",
    "赫兹 = Hz",
    "伏特 = V",
    "(^逗号[，。]?|[，。]?逗号$) = ，",
    "(^句号[，。]?|[，。]?句号$) = 。",
    "(^问号[，。]?|[，。]?问号$) = ？",
];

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
            let line = raw_line.as_ref().trim();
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
    let rules = CompiledRules::compile(content.lines());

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
}
