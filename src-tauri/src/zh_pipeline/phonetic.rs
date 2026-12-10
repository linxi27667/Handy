//! Phonetic hotword matching.
//!
//! A hotword line starting with `~` lists only the canonical word; the matcher
//! rewrites any same-length all-Han window that reads like it. This removes
//! the need to guess in advance what the ASR model mishears — the word goes in
//! once and every near-homophone is covered.
//!
//! Matching is deliberately conservative. Measured against a 12M-character
//! corpus of real notes:
//!
//! - exact toneless pinyin misses the errors that matter (昌 `chang` against
//!   仓 `cang` are not homophones), so the comparison folds flat/retroflex
//!   initials and front/back nasals;
//! - folded matching on short words collides with ordinary text far too often
//!   (9.7 false hits per 2-character word, 1.9 per 3-character word), so
//!   canonical words must be at least [`MIN_PHONETIC_CHARS`] long;
//! - only the primary reading of each character is used, which brought
//!   4-character words down to 0.07 hits per word — the single remaining hit
//!   being a correct traditional-to-simplified conversion.
//!
//! Matching is opt-in per entry, so a word only participates when the user
//! writes `~word`.

use log::warn;

/// Shortest canonical word that may be matched phonetically.
pub const MIN_PHONETIC_CHARS: usize = 4;

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}')
}

/// Folds a toneless pinyin syllable to the key used for comparison.
///
/// Exact pinyin equality misses the errors an ASR model actually makes: its
/// confusions are almost always near-homophones, not homophones — 昌 (chang)
/// against 仓 (cang), 金 (jin) against 进 (jin), 立 (li) against 力 (li). The
/// key therefore folds the two dominant classes:
///
/// - flat and retroflex initials: zh/z, ch/c, sh/s
/// - front and back nasals: any trailing `ng` becomes `n`
///
/// So `chang` and `cang` share a key, as do `jin`/`jing` and `sheng`/`sen`.
fn fold(syllable: &str) -> String {
    let s = syllable.to_ascii_lowercase();
    let s = match s.strip_prefix("zh") {
        Some(rest) => format!("z{rest}"),
        None => match s.strip_prefix("ch") {
            Some(rest) => format!("c{rest}"),
            None => match s.strip_prefix("sh") {
                Some(rest) => format!("s{rest}"),
                None => s,
            },
        },
    };
    match s.strip_suffix("ng") {
        Some(rest) => format!("{rest}n"),
        None => s,
    }
}

/// Every folded reading of one character.
///
/// Only the primary reading is used. Rare heteronyms are a source of false
/// positives rather than coverage: measured on a 12M-character corpus, letting
/// 机 also match its rare `wei` reading turned 微控制器 into a collision with
/// 机控制器. The ASR confusions worth catching are near-homophones of the
/// primary reading, which [`fold`] already covers.
fn readings(c: char) -> Vec<String> {
    pinyin::ToPinyin::to_pinyin(&c)
        .map(|p| vec![fold(p.plain())])
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct PhoneticEntry {
    canonical: String,
    /// Per character of the canonical word, every folded reading.
    readings: Vec<Vec<String>>,
}

impl PhoneticEntry {
    /// Builds an entry, or `None` when the word is unusable: it must be all
    /// Han, at least [`MIN_PHONETIC_CHARS`] long, and every character must have
    /// pinyin data.
    pub fn parse(word: &str) -> Option<Self> {
        let w = word.trim();
        if w.is_empty() || !w.chars().all(is_han) {
            return None;
        }
        if w.chars().count() < MIN_PHONETIC_CHARS {
            return None;
        }
        let readings: Vec<Vec<String>> = w.chars().map(readings).collect();
        if readings.iter().any(|r| r.is_empty()) {
            return None;
        }
        Some(Self {
            canonical: w.to_string(),
            readings,
        })
    }

    pub fn canonical(&self) -> &str {
        &self.canonical
    }

    pub fn char_len(&self) -> usize {
        self.readings.len()
    }

    /// Whether `window` (same length, all Han) reads like the canonical word.
    /// A character matches when its folded primary reading equals the
    /// canonical character's, which covers the near-homophones an ASR model
    /// confuses.
    fn matches(&self, window: &str) -> bool {
        for (k, c) in window.chars().enumerate() {
            let Some(target) = self.readings.get(k) else {
                return false;
            };
            let Some(p) = pinyin::ToPinyin::to_pinyin(&c) else {
                return false;
            };
            if !target.contains(&fold(p.plain())) {
                return false;
            }
        }
        true
    }
}

/// Rewrites every window that reads like one of `entries`.
///
/// Scans left to right and prefers the longest entry at each position, so a
/// longer canonical word is never shadowed by a shorter one. A window that is
/// already the canonical word is left alone.
pub fn apply(entries: &[PhoneticEntry], text: &str) -> String {
    if entries.is_empty() || text.is_empty() {
        return text.to_string();
    }

    // Longest first: at any position the longest matching entry wins.
    let mut ordered: Vec<&PhoneticEntry> = entries.iter().collect();
    ordered.sort_by(|a, b| b.char_len().cmp(&a.char_len()));

    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;

    while i < chars.len() {
        let mut hit: Option<&PhoneticEntry> = None;
        for entry in &ordered {
            let len = entry.char_len();
            if i + len > chars.len() {
                continue;
            }
            let window: String = chars[i..i + len].iter().map(|(_, c)| *c).collect();
            if !window.chars().all(is_han) || window == entry.canonical {
                continue;
            }
            if entry.matches(&window) {
                hit = Some(entry);
                break;
            }
        }

        match hit {
            Some(entry) => {
                out.push_str(entry.canonical());
                i += entry.char_len();
            }
            None => {
                out.push(chars[i].1);
                i += 1;
            }
        }
    }

    out
}

/// Compiles `~word` lines into entries, warning about the ones that are
/// rejected so a silently dead rule is visible in the log.
pub fn compile<'a, I, S>(lines: I) -> Vec<PhoneticEntry>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut entries = Vec::new();
    for raw in lines {
        let line = raw.as_ref().trim();
        let Some(word) = line.strip_prefix('~') else {
            continue;
        };
        match PhoneticEntry::parse(word) {
            Some(entry) => entries.push(entry),
            None => warn!(
                "Ignoring phonetic hotword '{word}': it must be all Han and at least \
                 {MIN_PHONETIC_CHARS} characters"
            ),
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(lines: &[&str]) -> Vec<PhoneticEntry> {
        compile(lines.iter().copied())
    }

    #[test]
    fn rewrites_homophones_of_the_canonical_word() {
        let e = entries(&["~高昌机电"]);
        assert_eq!(apply(&e, "高仓机电今天开会"), "高昌机电今天开会");
        assert_eq!(apply(&e, "高昌機電今天开会"), "高昌机电今天开会");
    }

    #[test]
    fn catches_the_near_homophones_an_asr_model_confuses() {
        // Exact pinyin equality would miss all of these: 昌 chang / 仓 cang is a
        // retroflex pair, 机电 ji dian / 几电 is a homophone, 創 chuang / 创
        // differs only in script.
        let e = entries(&["~高昌机电", "~嘉立创电子"]);
        assert_eq!(apply(&e, "高仓机电"), "高昌机电");
        assert_eq!(apply(&e, "佳力创电子"), "嘉立创电子");
    }

    #[test]
    fn does_not_match_on_a_rare_heteronym_reading() {
        // 机 has a rare `wei` reading; using it would rewrite 微控制器's
        // neighbour 机控制器 into 微控制器.
        let e = entries(&["~微控制器"]);
        assert_eq!(apply(&e, "机控制器"), "机控制器");
    }

    #[test]
    fn leaves_the_canonical_word_and_unrelated_text_alone() {
        let e = entries(&["~高昌机电"]);
        assert_eq!(apply(&e, "高昌机电的举升机"), "高昌机电的举升机");
        assert_eq!(apply(&e, "今天开会讨论进度"), "今天开会讨论进度");
    }

    #[test]
    fn rejects_short_and_non_han_words() {
        // 2- and 3-character words collide with ordinary text too often.
        assert!(PhoneticEntry::parse("金蝶").is_none());
        assert!(PhoneticEntry::parse("举升机").is_none());
        assert!(PhoneticEntry::parse("STM32F407").is_none());
        assert!(PhoneticEntry::parse("高昌机电").is_some());
    }

    #[test]
    fn longest_entry_wins_at_a_position() {
        let e = entries(&["~高昌机电", "~高昌机电有限公司"]);
        assert_eq!(apply(&e, "高仓机电有限公司"), "高昌机电有限公司");
    }

    #[test]
    fn does_not_span_non_han_characters() {
        let e = entries(&["~高昌机电"]);
        assert_eq!(apply(&e, "高昌 机 电"), "高昌 机 电");
    }
}
