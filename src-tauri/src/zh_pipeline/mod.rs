//! Deterministic Chinese post-processing pipeline:
//! 1. Engineering spoken normalization & token protection (`engineering`)
//! 2. Chinese numeral ITN (`chinese_to_num`) + digit-gated engineering units
//! 3. Alias & regex replacement rules (`zh_hotwords.txt` / `zh_rules.txt` / settings)
//! 4. CJK–ASCII spacing & spelled-letter merging (`adjust_space`)

pub mod engineering;
pub mod itn;
pub mod phonetic;
pub mod rules;
pub mod spacing;

use crate::audio_toolkit::OutputLanguageEvidence;
use crate::settings::AppSettings;
use std::path::Path;

fn is_han(c: char) -> bool {
    matches!(
        c,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{3134F}'
    )
}

fn is_kana(c: char) -> bool {
    matches!(
        c,
        '\u{3040}'..='\u{309F}'
            | '\u{30A0}'..='\u{30FA}'
            | '\u{30FC}'..='\u{30FF}'
            | '\u{31F0}'..='\u{31FF}'
            | '\u{FF66}'..='\u{FF9F}'
    )
}

/// Returns `true` when the text/evidence represents Chinese output rather than
/// Japanese, Korean, or pure non-CJK speech.
pub fn is_chinese_context(text: &str, output_language: &OutputLanguageEvidence) -> bool {
    if let Some(lang) = output_language.language() {
        let base = lang.split(&['-', '_'][..]).next().unwrap_or("");
        if base.eq_ignore_ascii_case("ja") || base.eq_ignore_ascii_case("ko") {
            return false;
        }
        if base.eq_ignore_ascii_case("zh") || base.eq_ignore_ascii_case("yue") {
            return true;
        }
    }

    if text.chars().any(is_kana) {
        return false;
    }

    text.chars().any(is_han)
}

/// Runs the configured Chinese enhancement stages on `text`.
pub fn apply(
    text: &str,
    settings: &AppSettings,
    output_language: &OutputLanguageEvidence,
    app_data_dir: Option<&Path>,
) -> String {
    if text.is_empty() || !is_chinese_context(text, output_language) {
        return text.to_string();
    }

    let mut out = if settings.zh_itn_enabled {
        let pre = engineering::normalize_spoken_engineering(text);
        let itn_out = itn::chinese_to_num(&pre);
        engineering::normalize_engineering_units(&itn_out)
    } else {
        text.to_string()
    };

    if settings.zh_rules_enabled {
        out = rules::apply_all(&out, &settings.zh_replacement_rules, app_data_dir);
    }

    if settings.zh_spacing_enabled {
        out = spacing::adjust_space(&out);
    }

    out
}

/// Deterministic helper used in unit tests without requiring an `AppSettings` instance.
#[cfg(test)]
pub fn apply_with_rules(
    text: &str,
    itn_enabled: bool,
    rules_enabled: bool,
    spacing_enabled: bool,
    inline_rules: &[String],
    extra_rules: &rules::CompiledRules,
) -> String {
    let mut out = if itn_enabled {
        let pre = engineering::normalize_spoken_engineering(text);
        let itn_out = itn::chinese_to_num(&pre);
        engineering::normalize_engineering_units(&itn_out)
    } else {
        text.to_string()
    };

    if rules_enabled {
        out = rules::builtin_default_rules().apply(&out);
        if !inline_rules.is_empty() {
            out = rules::CompiledRules::compile(inline_rules).apply(&out);
        }
        out = extra_rules.apply(&out);
    }

    if spacing_enabled {
        out = spacing::adjust_space(&out);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_japanese_and_pure_english() {
        assert!(!is_chinese_context(
            "今日はいい天気です",
            &OutputLanguageEvidence::Unknown
        ));
        assert!(!is_chinese_context(
            "東京大学",
            &OutputLanguageEvidence::UserSelected("ja".to_string())
        ));
        assert!(!is_chinese_context(
            "Hello world twenty five",
            &OutputLanguageEvidence::UserSelected("en".to_string())
        ));
        assert!(is_chinese_context(
            "今天用了Hello测试",
            &OutputLanguageEvidence::ModelDetected("en".to_string())
        ));
    }

    #[test]
    fn runs_end_to_end_chinese_pipeline() {
        let inline = vec![
            "知识库|纸库".to_string(),
            "(?i)k3cloud = K3Cloud".to_string(),
        ];
        let extra = rules::CompiledRules::compile(["AI|A角"]);
        let res = apply_with_rules(
            "今天十二月九号用A角把k3cloud资料沉淀到纸库，共二十五条，电池五千毫安时。",
            true,
            true,
            true,
            &inline,
            &extra,
        );
        assert_eq!(
            res,
            "今天12月9号用 AI 把 K3Cloud 资料沉淀到知识库，共25条，电池 5000mAh。"
        );
    }

    #[test]
    fn runs_end_to_end_engineering_dictation_with_phonetic_units_and_punctuation() {
        let inline = vec![
            "~微控制器".to_string(),
            "STM32|STM三二".to_string(),
            r"(?i)(?-u:\b)websocket(?-u:\b) = WebSocket".to_string(),
        ];
        let extra = rules::CompiledRules::compile(["TypeScript|TS脚本", r"\[breath\] ="]);
        let res = apply_with_rules(
            "这块为控制器用STM三二[breath]，主频一百六十八兆赫兹，延迟二十毫秒，通过websocket连TS脚本，执行--release打包，句号",
            true,
            true,
            true,
            &inline,
            &extra,
        );
        assert_eq!(
            res,
            "这块微控制器用 STM32，主频 168MHz，延迟 20ms，通过 WebSocket 连 TypeScript，执行 --release 打包。"
        );
    }
}
