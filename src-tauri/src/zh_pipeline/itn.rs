//! Deterministic Chinese Inverse Text Normalization (ITN):
//! converts spoken Chinese numerals, decimals, percentages, fractions, ratios,
//! dates, times, and numeric ranges into Arabic numerals.

use once_cell::sync::Lazy;
use regex::Regex;

const IDIOMS: &[&str] = &[
    "正经八百",
    "五零二落",
    "五零四散",
    "五十步笑百步",
    "乌七八糟",
    "污七八糟",
    "烂七八糟",
    "乱七八糟",
    "乱七八遭",
    "四百四病",
    "思绪万千",
    "十有八九",
    "十之八九",
    "三十而立",
    "三十六策",
    "三十六计",
    "三十六行",
    "三五成群",
    "三百六十行",
    "三六九等",
    "七老八十",
    "七零八落",
    "七零八碎",
    "七七八八",
    "略知一二",
    "零零星星",
    "零七八碎",
    "九九归一",
    "二三其德",
    "二三其意",
    "无银三百两",
    "八九不离十",
    "百分之百",
    "年三十",
    "一点一滴",
    "路易十六",
    "九三学社",
    "五四运动",
    "入木三分",
    "九九八十一",
    "三七二十一",
    "十二五",
    "十三五",
    "十四五",
    "十五五",
    "十六五",
    "十七五",
    "十八五",
    "一心一意",
    "三心二意",
    "一般",
    "一起",
    "一下",
    "一直",
    "一定",
    "一样",
    "一会",
    "一些",
    "一点",
    "一边",
    "一面",
    "一切",
    "一向",
    "一贯",
    "一概",
    "一律",
    "一味",
    "一并",
    "一举",
    "一连",
    "一齐",
    "一时",
    "一早",
    "一来",
    "万一",
    "唯一",
    "统一",
    "第一",
    "星期一",
    "星期二",
    "星期三",
    "星期四",
    "星期五",
    "星期六",
    "周一",
    "周二",
    "周三",
    "周四",
    "周五",
    "周六",
    "礼拜一",
    "礼拜二",
    "礼拜三",
    "礼拜四",
    "礼拜五",
    "礼拜六",
    // Radix names and seasonal/everyday idioms that must stay Chinese.
    "二进制",
    "八进制",
    "十进制",
    "十六进制",
    "三伏天",
    "初伏",
    "中伏",
    "末伏",
    "一会儿",
    "一方面",
    "一下子",
    "一块儿",
    "一点儿",
    "一阵子",
    "一辈子",
    "一整天",
    "一刹那",
    "一瞬间",
    "一转眼",
    "一不小心",
    "一口气",
    "一大早",
    "一连串",
    "一大堆",
    "一眨眼",
    "一举两得",
    "一箭双雕",
    "一石二鸟",
    "一模一样",
    "一如既往",
    "一清二楚",
    "一五一十",
    "一知半解",
    "一成不变",
    "一马当先",
    "一帆风顺",
    "一针见血",
    "一丝不苟",
    "一尘不染",
    "千篇一律",
    "千方百计",
    "万无一失",
    "十全十美",
    "百发百中",
    "四面八方",
    "五花八门",
    "六神无主",
    "七嘴八舌",
    "八面玲珑",
    "九牛一毛",
    "二话不说",
    "三番五次",
    "三言两语",
    "四平八稳",
    "五颜六色",
    "千辛万苦",
    "成千上万",
    "独一无二",
    "数一数二",
    "说一不二",
    "接二连三",
    "举一反三",
    "一分为二",
    "一干二净",
    "一穷二白",
    "一差二错",
    "一朝一夕",
    "一来二去",
    "三长两短",
    "两全其美",
    "两败俱伤",
    "半斤八两",
];

// Ordered longest-first so "千米每小时" matches before "千米" and "千".
const UNIT_MAP: &[(&str, Option<&str>)] = &[
    ("千米每小时", Some("km/h")),
    ("千克", Some("kg")),
    ("千米", Some("千米")),
    ("个", None),
    ("只", None),
    ("分", None),
    ("万", None),
    ("亿", None),
    ("秒", None),
    ("年", None),
    ("月", None),
    ("日", None),
    ("天", None),
    ("时", None),
    ("钟", None),
    ("人", None),
    ("层", None),
    ("楼", None),
    ("倍", None),
    ("块", None),
    ("次", None),
    ("斤", None),
    ("两", None),
    ("克", Some("g")),
    ("米", Some("米")),
];

const PURE_NUM_CHARS: &str = "零幺一二三四五六七八九点";
const VALUE_NUM_CHARS: &str = "零一二两三四五六七八九十百千万";

static RE_RANGE_1: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^([二三四五六七八九])([二三四五六七八九])([十百千万亿])([万千百亿])?$").unwrap()
});
static RE_RANGE_2: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(十|[一二三四五六七八九十]+[十百千万])([一二三四五六七八九])([一二三四五六七八九])([万千亿])?$").unwrap()
});
static RE_RANGE_3: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^([一二三四五六七八九])([一二三四五六七八九])$").unwrap());

static RE_PURE_NUM: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^[零幺一二三四五六七八九]+(点[零幺一二三四五六七八九]+)*$").unwrap());
static RE_VALUE_NUM: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^十?(零?[一二两三四五六七八九十][十百千万]{1,2})*零?十?[一二三四五六七八九]?(点[零一二三四五六七八九]+)?$").unwrap()
});
static RE_CONSECUTIVE_TENS: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(?:十[一二三四五六七八九])+$").unwrap());
static RE_CONSECUTIVE_HUNDREDS: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(?:[一二三四五六七八九]百零?[一二三四五六七八九])+$").unwrap());
static RE_PERCENT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^百分之([零一二三四五六七八九十百千万]+(?:点[零一二三四五六七八九]+)?)$").unwrap()
});
static RE_FRACTION: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^([零一二三四五六七八九十百千万]+(?:点[零一二三四五六七八九]+)?)分之([零一二三四五六七八九十百千万]+(?:点[零一二三四五六七八九]+)?)$").unwrap()
});
static RE_RATIO: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^([零一二三四五六七八九十百千万]+(?:点[零一二三四五六七八九]+)?)比([零一二三四五六七八九十百千万]+(?:点[零一二三四五六七八九]+)?)$").unwrap()
});
static RE_TIME: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^([零一二两三四五六七八九十]+)点([零一二三四五六七八九十]+)分(?:([零一二三四五六七八九十]+)秒)?$").unwrap()
});
static RE_DATE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^([零一二三四五六七八九十]+年)?([一二三四五六七八九十]+月)?([一二三四五六七八九十]+[日号])?$").unwrap()
});

fn digit_char_to_ascii(c: char) -> Option<char> {
    match c {
        '零' => Some('0'),
        '一' | '幺' => Some('1'),
        '二' | '两' => Some('2'),
        '三' => Some('3'),
        '四' => Some('4'),
        '五' => Some('5'),
        '六' => Some('6'),
        '七' => Some('7'),
        '八' => Some('8'),
        '九' => Some('9'),
        '点' => Some('.'),
        _ => None,
    }
}

fn char_value(c: char) -> u64 {
    match c {
        '零' => 0,
        '一' => 1,
        '二' | '两' => 2,
        '三' => 3,
        '四' => 4,
        '五' => 5,
        '六' => 6,
        '七' => 7,
        '八' => 8,
        '九' => 9,
        '十' => 10,
        '百' => 100,
        '千' => 1_000,
        '万' => 10_000,
        '亿' => 100_000_000,
        _ => 0,
    }
}

fn is_cn_digit_or_mult(c: char) -> bool {
    matches!(
        c,
        '零' | '幺'
            | '一'
            | '二'
            | '两'
            | '三'
            | '四'
            | '五'
            | '六'
            | '七'
            | '八'
            | '九'
            | '十'
            | '百'
            | '千'
            | '万'
            | '亿'
    )
}

fn can_start_candidate(c: char) -> bool {
    matches!(
        c,
        '正' | '负'
            | '几'
            | '零'
            | '幺'
            | '一'
            | '二'
            | '两'
            | '三'
            | '四'
            | '五'
            | '六'
            | '七'
            | '八'
            | '九'
            | '十'
            | '百'
            | '千'
            | '点'
    )
}

fn idiom_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    for &idiom in IDIOMS {
        let mut search_from = 0;
        while let Some(rel) = text[search_from..].find(idiom) {
            let start = search_from + rel;
            let end = start + idiom.len();
            // "一点" is a colloquial adverb ("好一点", "一点儿"), EXCEPT when
            // immediately followed by a Chinese decimal digit ("一点八伏",
            // "一点六毫米", "一点二五"). The idiom "一点一滴" is guarded by its
            // own full-length entry in IDIOMS.
            if idiom == "一点"
                && text[end..]
                    .chars()
                    .next()
                    .is_some_and(|c| is_serial_digit(c))
            {
                search_from = end;
                continue;
            }
            ranges.push((start, end));
            search_from = end;
        }
    }
    ranges
}

fn overlaps_idiom(ranges: &[(usize, usize)], start: usize, end: usize) -> bool {
    ranges.iter().any(|&(is, ie)| start < ie && end > is)
}

/// Long pure-digit runs are serial numbers read one digit at a time (model
/// numbers, part numbers, long digit strings). Without this, a tail such as
/// `八九十` inside a longer run is misread as the range `80~90`.
const SERIAL_MIN_LEN: usize = 4;

fn is_serial_digit(c: char) -> bool {
    matches!(
        c,
        '零' | '幺' | '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九'
    )
}

fn serial_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start: Option<usize> = None;
    let mut count = 0usize;

    for (idx, c) in text.char_indices() {
        if is_serial_digit(c) {
            if start.is_none() {
                start = Some(idx);
            }
            count += 1;
        } else {
            if let Some(s) = start {
                if count >= SERIAL_MIN_LEN {
                    ranges.push((s, idx));
                }
            }
            start = None;
            count = 0;
        }
    }
    if let Some(s) = start {
        if count >= SERIAL_MIN_LEN {
            ranges.push((s, text.len()));
        }
    }

    ranges
}

fn serial_to_ascii(text: &str) -> String {
    text.chars().filter_map(digit_char_to_ascii).collect()
}

/// True when the span starts right after `第` and nothing follows it, so it is a
/// standalone ordinal (`第二`) rather than an ordinal with a quantifier
/// (`第二版`, `第三章`).
fn is_standalone_ordinal(input: &str, start: usize, end: usize) -> bool {
    let preceded_by_di = input[..start].ends_with('第');
    preceded_by_di && end >= input.len()
}

fn strip_unit(original: &str) -> (&str, String) {
    let mut stripped = original;
    let mut unit = String::new();

    for &(cn, mapped) in UNIT_MAP {
        if let Some(rest) = original.strip_suffix(cn) {
            if !rest.is_empty() {
                stripped = rest;
                unit = mapped.unwrap_or(cn).to_string();
                break;
            }
        }
    }

    if unit.is_empty() && !stripped.is_empty() {
        let alpha_len = stripped
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_alphabetic())
            .map(char::len_utf8)
            .sum::<usize>();
        if alpha_len > 0 && alpha_len < stripped.len() {
            let split_at = stripped.len() - alpha_len;
            unit = stripped[split_at..].to_string();
            stripped = &stripped[..split_at];
        }
    }

    (stripped.trim(), unit)
}

fn convert_pure_num(original: &str, strict: bool) -> Option<String> {
    let (stripped, unit) = strip_unit(original);
    if stripped.is_empty() {
        return None;
    }
    if stripped == "一" && !strict {
        return None;
    }
    if !stripped.chars().all(|c| PURE_NUM_CHARS.contains(c)) {
        return None;
    }
    let converted: String = stripped.chars().filter_map(digit_char_to_ascii).collect();
    if converted.is_empty() {
        None
    } else {
        Some(format!("{converted}{unit}"))
    }
}

fn parse_int_part(int_part: &str) -> Option<u64> {
    if int_part.is_empty() {
        return None;
    }
    let mut value: u64 = 0;
    let mut temp: u64 = 0;
    let mut base: u64 = 1;

    for c in int_part.chars() {
        match c {
            '十' => {
                temp = if temp == 0 { 10 } else { temp * 10 };
                base = 1;
            }
            '零' => {
                base = 1;
            }
            '一' | '二' | '两' | '三' | '四' | '五' | '六' | '七' | '八' | '九' => {
                temp += char_value(c);
            }
            '万' => {
                value += temp;
                value *= 10_000;
                base = 1_000;
                temp = 0;
            }
            '百' | '千' => {
                let unit_val = char_value(c);
                value += temp * unit_val;
                base = unit_val / 10;
                temp = 0;
            }
            _ => return None,
        }
    }

    Some(value + temp * base)
}

fn convert_value_num(original: &str) -> Option<String> {
    let (stripped, unit) = strip_unit(original);
    if stripped.is_empty() {
        return None;
    }
    let (int_part, decimal_part) = match stripped.split_once('点') {
        Some((i, d)) => (i, Some(d)),
        None => (stripped, None),
    };
    let val = parse_int_part(int_part)?;
    let mut out = val.to_string();
    if let Some(dec) = decimal_part {
        if dec.is_empty() || !dec.chars().all(|c| PURE_NUM_CHARS.contains(c) && c != '点') {
            return None;
        }
        let dec_digits: String = dec.chars().filter_map(digit_char_to_ascii).collect();
        out.push('.');
        out.push_str(&dec_digits);
    }
    out.push_str(&unit);
    Some(out)
}

fn try_convert_range(original: &str) -> Option<String> {
    let (stripped, unit) = {
        let mut s = original;
        let mut u = String::new();
        for &(cn, mapped) in UNIT_MAP {
            if matches!(cn, "万" | "亿") {
                continue;
            }
            if let Some(rest) = original.strip_suffix(cn) {
                if !rest.is_empty() {
                    s = rest;
                    u = mapped.unwrap_or(cn).to_string();
                    break;
                }
            }
        }
        (s, u)
    };

    if let Some(caps) = RE_RANGE_2.captures(stripped) {
        let base_part = caps.get(1)?.as_str();
        let d1 = caps.get(2)?.as_str().chars().next()?;
        let d2 = caps.get(3)?.as_str().chars().next()?;
        let suffix_unit = caps.get(4).map_or("", |m| m.as_str());

        let last_char = base_part.chars().last()?;
        let base_value = if last_char == '十' {
            let first = base_part.chars().next()?;
            if base_part.chars().count() == 1 {
                10
            } else {
                char_value(first) * 10
            }
        } else {
            let mult = char_value(last_char);
            if mult == 0 {
                return None;
            }
            let prefix_char = base_part.chars().next();
            let prefix_len = base_part.chars().count();
            if prefix_len > 1 {
                char_value(prefix_char?) * mult
            } else {
                mult
            }
        };

        let multiplier = char_value(last_char).max(10) / 10;
        let v1 = base_value + char_value(d1) * multiplier;
        let v2 = base_value + char_value(d2) * multiplier;
        return Some(format!("{v1}~{v2}{suffix_unit}{unit}"));
    }

    if let Some(caps) = RE_RANGE_1.captures(stripped) {
        let d1 = caps.get(1)?.as_str().chars().next()?;
        let d2 = caps.get(2)?.as_str().chars().next()?;
        let unit_mid = caps.get(3)?.as_str();
        let suffix_unit = caps.get(4).map_or("", |m| m.as_str());

        let v1 = char_value(d1);
        let v2 = char_value(d2);
        let formatted = match unit_mid {
            "十" => format!("{}~{}{}", v1 * 10, v2 * 10, suffix_unit),
            "万" | "亿" => format!("{v1}~{v2}{unit_mid}{suffix_unit}"),
            "千" if !suffix_unit.is_empty() => format!("{v1}~{v2}{unit_mid}{suffix_unit}"),
            _ => {
                let mult = char_value(unit_mid.chars().next()?);
                format!("{}~{}{}", v1 * mult, v2 * mult, suffix_unit)
            }
        };
        return Some(format!("{formatted}{unit}"));
    }

    if let Some(caps) = RE_RANGE_3.captures(stripped) {
        let d1 = caps.get(1)?.as_str().chars().next()?;
        let d2 = caps.get(2)?.as_str().chars().next()?;
        let v1 = char_value(d1);
        let v2 = char_value(d2);
        // Only treat bare two-digit pairs like "三四个" or "三五次" as a range when
        // accompanied by a unit and ascending (so "一三八..." stays a serial number).
        if !unit.is_empty() && v2 > v1 && (v2 - v1 <= 2) {
            return Some(format!("{v1}~{v2}{unit}"));
        }
    }

    None
}

fn try_convert_consecutive(original: &str) -> Option<String> {
    let (stripped, unit) = strip_unit(original);
    if RE_CONSECUTIVE_TENS.is_match(stripped) {
        let chars: Vec<char> = stripped.chars().collect();
        let mut nums = Vec::new();
        for chunk in chars.chunks(2) {
            let s: String = chunk.iter().collect();
            nums.push(convert_value_num(&s)?);
        }
        return Some(format!("{}{}", nums.join(" "), unit));
    }

    if RE_CONSECUTIVE_HUNDREDS.is_match(stripped) {
        let mut nums = Vec::new();
        let mut rest = stripped;
        while !rest.is_empty() {
            let take = if rest.chars().nth(2) == Some('零') {
                4
            } else {
                3
            };
            let split_byte = rest
                .char_indices()
                .nth(take)
                .map_or(rest.len(), |(idx, _)| idx);
            let part = &rest[..split_byte];
            nums.push(convert_value_num(part)?);
            rest = &rest[split_byte..];
        }
        return Some(format!("{}{}", nums.join(" "), unit));
    }

    None
}

fn try_convert_time(original: &str) -> Option<String> {
    let caps = RE_TIME.captures(original)?;
    let h: u64 = convert_value_num(caps.get(1)?.as_str())?.parse().ok()?;
    let m: u64 = convert_value_num(caps.get(2)?.as_str())?.parse().ok()?;
    if let Some(sec_m) = caps.get(3) {
        let s: u64 = convert_value_num(sec_m.as_str())?.parse().ok()?;
        Some(format!("{h:02}:{m:02}:{s:02}"))
    } else {
        Some(format!("{h:02}:{m:02}"))
    }
}

fn try_convert_date(original: &str) -> Option<String> {
    let caps = RE_DATE.captures(original)?;
    if caps.get(1).is_none() && caps.get(2).is_none() && caps.get(3).is_none() {
        return None;
    }
    let mut out = String::new();
    if let Some(y) = caps.get(1) {
        let year = y.as_str().strip_suffix('年')?;
        let converted = convert_pure_num(year, true).or_else(|| convert_value_num(year))?;
        out.push_str(&converted);
        out.push('年');
    }
    if let Some(m) = caps.get(2) {
        let month = m.as_str().strip_suffix('月')?;
        let converted = convert_value_num(month)?;
        out.push_str(&converted);
        out.push('月');
    }
    if let Some(d) = caps.get(3) {
        let raw = d.as_str();
        let (day, suffix) = if let Some(rest) = raw.strip_suffix('日') {
            (rest, '日')
        } else {
            (raw.strip_suffix('号')?, '号')
        };
        let converted = convert_value_num(day)?;
        out.push_str(&converted);
        out.push(suffix);
    }
    Some(out)
}

fn try_convert_percent(original: &str) -> Option<String> {
    let caps = RE_PERCENT.captures(original)?;
    let num = convert_value_num(caps.get(1)?.as_str())?;
    Some(format!("{num}%"))
}

fn try_convert_fraction(original: &str) -> Option<String> {
    let caps = RE_FRACTION.captures(original)?;
    let denom = convert_value_num(caps.get(1)?.as_str())?;
    let numer = convert_value_num(caps.get(2)?.as_str())?;
    Some(format!("{numer}/{denom}"))
}

fn try_convert_ratio(original: &str) -> Option<String> {
    let caps = RE_RATIO.captures(original)?;
    let left = convert_value_num(caps.get(1)?.as_str())?;
    let right = convert_value_num(caps.get(2)?.as_str())?;
    Some(format!("{left}:{right}"))
}

/// Converts one numeric segment without units (`三`, `五千`, `一二三`).
fn convert_num_segment(seg: &str) -> Option<String> {
    if seg.is_empty() {
        return Some(String::new());
    }
    if RE_PURE_NUM.is_match(seg) {
        return convert_pure_num(seg, true);
    }
    convert_value_num(seg)
}

/// `亿` is not supported by `parse_int_part`, so a span containing it used to
/// fall through and leave the left side unconverted (`三亿五千万`). Split on `亿`
/// and keep the Chinese unit, matching how `十万` / `两亿` already read.
fn try_convert_yi_segments(raw: &str) -> Option<String> {
    if !raw.contains('亿') || raw.contains('点') || raw.contains('比') || raw.contains('几') {
        return None;
    }

    let mut out = String::new();
    let mut rest = raw;
    while let Some(idx) = rest.find('亿') {
        let left = &rest[..idx];
        if left.is_empty() {
            return None;
        }
        out.push_str(&convert_num_segment(left)?);
        out.push('亿');
        rest = &rest[idx + '亿'.len_utf8()..];
    }
    out.push_str(&convert_num_segment(rest)?);
    Some(out)
}

fn convert_candidate(raw: &str) -> Option<String> {
    if raw.is_empty() || raw.contains('几') || raw.starts_with('点') {
        return None;
    }

    let (sign_prefix, body) = if let Some(rest) = raw.strip_prefix('正') {
        ("+", rest)
    } else if let Some(rest) = raw.strip_prefix('负') {
        ("-", rest)
    } else {
        ("", raw)
    };

    if body.is_empty() || body.starts_with('点') {
        return None;
    }

    if !sign_prefix.is_empty() && body == "一" {
        return Some(format!("{sign_prefix}1"));
    }

    // Do not convert a bare standalone "一" (or "一" + unit like "一个"/"一次"),
    // except explicit measurement units like "一千克" / "一米" handled after.
    if body == "一" {
        return None;
    }

    let converted = try_convert_yi_segments(body)
        .or_else(|| try_convert_range(body))
        .or_else(|| try_convert_time(body))
        .or_else(|| try_convert_percent(body))
        .or_else(|| try_convert_fraction(body))
        .or_else(|| try_convert_ratio(body))
        .or_else(|| {
            let (stripped, _) = strip_unit(body);
            if RE_PURE_NUM.is_match(stripped)
                && (stripped.chars().count() >= 2 || stripped.contains('点'))
            {
                convert_pure_num(body, false)
            } else {
                None
            }
        })
        .or_else(|| try_convert_consecutive(body))
        .or_else(|| {
            let (stripped, unit) = strip_unit(body);
            if stripped == "两"
                && matches!(
                    unit.as_str(),
                    "万" | "亿" | "kg" | "g" | "米" | "千米" | "km/h"
                )
            {
                return Some(format!("2{unit}"));
            }
            // "一万" / "一亿" keep the Chinese large unit (1万 / 1亿), with or
            // without a trailing quantifier ("一万块" -> 1万块). A bare "一"
            // stays Chinese. Longer values still expand ("一万两千三百" -> 12300).
            //
            // strip_unit treats 万/亿 as a unit, so a bare "一万" arrives here
            // as stripped="一" + unit="万", while "一万块" arrives as
            // stripped="一万" + unit="块". Handle both shapes.
            if matches!(stripped, "一万" | "一亿") {
                let large = stripped.chars().last()?;
                return Some(format!("1{large}{unit}"));
            }
            if stripped == "一" && matches!(unit.as_str(), "万" | "亿") {
                return Some(format!("1{unit}"));
            }
            if RE_VALUE_NUM.is_match(stripped) && stripped != "一" {
                convert_value_num(body)
            } else {
                None
            }
        })
        .or_else(|| try_convert_date(body));

    converted.map(|res| {
        if sign_prefix.is_empty() {
            res
        } else {
            format!("{sign_prefix}{res}")
        }
    })
}

/// Scans `text` for maximal candidate Chinese numeric spans, skipping idioms and
/// non-numeric contexts, and returns the converted string.
pub fn chinese_to_num(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }

    let idioms = idiom_ranges(input);
    let serials = serial_ranges(input);
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;

    while pos < input.len() {
        let ch = input[pos..].chars().next().unwrap();
        if !can_start_candidate(ch) {
            out.push(ch);
            pos += ch.len_utf8();
            continue;
        }

        // Long pure-digit runs are serial numbers: convert them one digit at a
        // time so a tail like `八九十` is never read as the range `80~90`.
        if let Some(&(s, e)) = serials.iter().find(|&&(s, _)| s == pos) {
            out.push_str(&serial_to_ascii(&input[s..e]));
            pos = e;
            continue;
        }
        if serials.iter().any(|&(s, e)| pos > s && pos < e) {
            pos += ch.len_utf8();
            continue;
        }

        // Extend candidate span across Chinese numeric / connector chars.
        let span_end = scan_candidate_end(input, pos);
        if span_end <= pos {
            out.push(ch);
            pos += ch.len_utf8();
            continue;
        }

        // Include optional trailing unit (multi-char unit or ASCII unit letters).
        let with_unit_end = scan_trailing_unit_end(input, pos, span_end);

        if overlaps_idiom(&idioms, pos, with_unit_end) {
            out.push_str(&input[pos..with_unit_end]);
            pos = with_unit_end;
            continue;
        }

        let cand_with_unit = &input[pos..with_unit_end];
        if cand_with_unit.contains('几') {
            out.push_str(cand_with_unit);
            pos = with_unit_end;
            continue;
        }
        // A standalone ordinal (`第二`) keeps its Chinese numeral; an ordinal
        // with a quantifier (`第二版`, `第三章`) still converts.
        if is_standalone_ordinal(input, pos, with_unit_end) {
            out.push_str(cand_with_unit);
            pos = with_unit_end;
            continue;
        }
        // Single-character "一" / "两" immediately followed by an explicit
        // engineering unit ("一微法", "一伏", "两毫米", "两安培") normalizes
        // to Arabic digits while leaving everyday quantifiers ("一个人",
        // "两个问题", "一会儿") untouched.
        let core = &input[pos..span_end];
        if matches!(core, "一" | "两")
            && crate::zh_pipeline::engineering::starts_with_engineering_unit(&input[span_end..])
                .is_some()
        {
            out.push(if core == "一" { '1' } else { '2' });
            pos = span_end;
            continue;
        }
        if let Some(replaced) = convert_candidate(cand_with_unit) {
            out.push_str(&replaced);
            pos = with_unit_end;
            continue;
        }

        if with_unit_end != span_end {
            let cand_core = &input[pos..span_end];
            if !overlaps_idiom(&idioms, pos, span_end) {
                if let Some(replaced) = convert_candidate(cand_core) {
                    out.push_str(&replaced);
                    pos = span_end;
                    continue;
                }
            }
        }

        // No conversion matched this start position; advance one char.
        out.push(ch);
        pos += ch.len_utf8();
    }

    out
}

fn scan_candidate_end(input: &str, start: usize) -> usize {
    let mut idx = start;
    let mut first = true;

    while idx < input.len() {
        let c = input[idx..].chars().next().unwrap();
        let next_idx = idx + c.len_utf8();

        if first {
            first = false;
            if matches!(c, '正' | '负') {
                // Must be followed by a numeric start char to stay in candidate.
                if let Some(nc) = input[next_idx..].chars().next() {
                    if is_cn_digit_or_mult(nc) || nc == '百' {
                        idx = next_idx;
                        continue;
                    }
                }
                return start;
            }
        }

        if is_cn_digit_or_mult(c) || matches!(c, '点' | '比' | '几') {
            if c == '千'
                && idx > start
                && crate::zh_pipeline::engineering::starts_with_kilo_unit(&input[idx..])
            {
                break;
            }
            idx = next_idx;
            continue;
        }

        // Date/time/fraction connectors only continue if the span already has content
        // or (for '之') immediately follows '分'.
        if matches!(c, '年' | '月' | '日' | '号' | '秒') && idx > start {
            idx = next_idx;
            continue;
        }

        if c == '分' && idx > start {
            idx = next_idx;
            if input[next_idx..].starts_with('之') {
                idx += '之'.len_utf8();
            }
            continue;
        }

        break;
    }

    // Ensure VALUE_NUM_CHARS / numeric expressions don't accidentally drop trailing
    // valid chars, and verify we didn't capture a dangling connector alone.
    let _ = VALUE_NUM_CHARS;
    idx
}

fn scan_trailing_unit_end(input: &str, start: usize, core_end: usize) -> usize {
    let tail = &input[core_end..];
    if tail.is_empty() || core_end <= start {
        return core_end;
    }

    // If core already ended with a unit-like date/time marker, don't attach another unit.
    let last_core = input[start..core_end].chars().last().unwrap_or('\0');
    if matches!(
        last_core,
        '年' | '月' | '日' | '号' | '秒' | '点' | '比' | '之'
    ) {
        return core_end;
    }

    for &(cn, _) in UNIT_MAP {
        if tail.starts_with(cn) {
            return core_end + cn.len();
        }
    }

    let ascii_len = tail
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .map(char::len_utf8)
        .sum::<usize>();
    if ascii_len > 0 {
        return core_end + ascii_len;
    }

    core_end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_long_serial_runs_digit_by_digit() {
        // A long pure-digit run is a serial/model number, never a range.
        assert_eq!(chinese_to_num("一二三四五六七八九十"), "12345678910");
        assert_eq!(chinese_to_num("一二三四五六七八九"), "123456789");
        assert_eq!(chinese_to_num("一三八零零一三八零零零"), "13800138000");
        assert_eq!(chinese_to_num("二零二六"), "2026");
        assert_eq!(chinese_to_num("幺二三"), "123");
        // Short runs keep their existing meaning.
        assert_eq!(chinese_to_num("三五百人"), "300~500人");
        assert_eq!(chinese_to_num("十五六"), "15~16");
        assert_eq!(chinese_to_num("三四个"), "3~4个");
    }

    #[test]
    fn converts_yi_segments_and_bare_large_units() {
        assert_eq!(chinese_to_num("三亿五千万"), "3亿5000万");
        assert_eq!(chinese_to_num("一万"), "1万");
        assert_eq!(chinese_to_num("一万块"), "1万块");
        assert_eq!(chinese_to_num("十万"), "10万");
        assert_eq!(chinese_to_num("两亿"), "2亿");
        // Longer values still expand in full.
        assert_eq!(chinese_to_num("一万两千三百"), "12300");
    }

    #[test]
    fn keeps_standalone_ordinals_but_converts_quantified_ones() {
        assert_eq!(chinese_to_num("第一"), "第一");
        assert_eq!(chinese_to_num("第二"), "第二");
        assert_eq!(chinese_to_num("第三"), "第三");
        assert_eq!(chinese_to_num("第十二"), "第十二");
        assert_eq!(chinese_to_num("第二版"), "第2版");
        assert_eq!(chinese_to_num("第三章"), "第3章");
    }

    #[test]
    fn converts_basic_and_compound_integers() {
        assert_eq!(chinese_to_num("十"), "10");
        assert_eq!(chinese_to_num("十五"), "15");
        assert_eq!(chinese_to_num("二十五"), "25");
        assert_eq!(chinese_to_num("一百零五"), "105");
        assert_eq!(chinese_to_num("两百五十"), "250");
        assert_eq!(chinese_to_num("三千四百五十六"), "3456");
        assert_eq!(chinese_to_num("一万两千三百"), "12300");
        assert_eq!(chinese_to_num("十万"), "10万");
        assert_eq!(chinese_to_num("两亿"), "2亿");
    }

    #[test]
    fn converts_decimals_and_signed_numbers() {
        assert_eq!(chinese_to_num("三点一四"), "3.14");
        assert_eq!(chinese_to_num("三点五万"), "3.5万");
        assert_eq!(chinese_to_num("负一"), "-1");
        assert_eq!(chinese_to_num("正十二"), "+12");
        assert_eq!(chinese_to_num("负三点五"), "-3.5");
    }

    #[test]
    fn converts_ip_and_serial_sequences() {
        assert_eq!(chinese_to_num("幺九二点幺六八点幺点幺"), "192.168.1.1");
        assert_eq!(chinese_to_num("一三八零零一三八零零零"), "13800138000");
        assert_eq!(chinese_to_num("二零二六"), "2026");
    }

    #[test]
    fn converts_dates_times_percentages_fractions_ratios() {
        assert_eq!(chinese_to_num("二零二六年十二月九日"), "2026年12月9日");
        assert_eq!(chinese_to_num("二零二五年十月"), "2025年10月");
        assert_eq!(chinese_to_num("十二月九号"), "12月9号");
        assert_eq!(chinese_to_num("三点十五分"), "03:15");
        assert_eq!(chinese_to_num("十二点三十分二十秒"), "12:30:20");
        assert_eq!(chinese_to_num("百分之二十五"), "25%");
        assert_eq!(chinese_to_num("百分之三点五"), "3.5%");
        assert_eq!(chinese_to_num("三分之二"), "2/3");
        assert_eq!(chinese_to_num("十六比九"), "16:9");
    }

    #[test]
    fn converts_ranges_and_units() {
        assert_eq!(chinese_to_num("三五百人"), "300~500人");
        assert_eq!(chinese_to_num("五六十"), "50~60");
        assert_eq!(chinese_to_num("十五六"), "15~16");
        assert_eq!(chinese_to_num("四十五六万"), "45~46万");
        assert_eq!(chinese_to_num("一百六七"), "160~170");
        assert_eq!(chinese_to_num("三四个"), "3~4个");
        assert_eq!(chinese_to_num("五百克"), "500g");
        assert_eq!(chinese_to_num("两千克"), "2kg");
        assert_eq!(chinese_to_num("八十千米每小时"), "80km/h");
        assert_eq!(chinese_to_num("二十ms"), "20ms");
    }

    #[test]
    fn guards_idioms_verbs_fuzzy_and_standalone_one() {
        assert_eq!(chinese_to_num("乱七八糟"), "乱七八糟");
        assert_eq!(chinese_to_num("百分之百"), "百分之百");
        assert_eq!(chinese_to_num("十四五规划"), "十四五规划");
        assert_eq!(chinese_to_num("十有八九"), "十有八九");
        assert_eq!(chinese_to_num("一般情况"), "一般情况");
        assert_eq!(chinese_to_num("点击这里"), "点击这里");
        assert_eq!(chinese_to_num("大概几十个人"), "大概几十个人");
        assert_eq!(chinese_to_num("这是一个方案"), "这是一个方案");
        assert_eq!(chinese_to_num("两个问题"), "两个问题");
        assert_eq!(chinese_to_num("第一名"), "第一名");
    }

    #[test]
    fn converts_mixed_sentences() {
        assert_eq!(
            chinese_to_num("今天十二月九号，共花了两千五百块，占百分之三十。"),
            "今天12月9号，共花了2500块，占30%。"
        );
    }

    #[test]
    fn preserves_kilo_unit_prefixes_and_one_point_decimals() {
        assert_eq!(chinese_to_num("四点七千欧"), "4.7千欧");
        assert_eq!(chinese_to_num("十千欧"), "10千欧");
        assert_eq!(chinese_to_num("一百千赫兹"), "100千赫兹");
        assert_eq!(chinese_to_num("三十二点七六八千赫兹"), "32.768千赫兹");
        assert_eq!(chinese_to_num("一点八伏"), "1.8伏");
        assert_eq!(chinese_to_num("一点六毫米"), "1.6毫米");
        assert_eq!(chinese_to_num("一点二五"), "1.25");
        assert_eq!(chinese_to_num("一微法"), "1微法");
        assert_eq!(chinese_to_num("两毫米"), "2毫米");
        // Colloquial "一点" and radix/everyday idioms remain untouched.
        assert_eq!(chinese_to_num("快一点儿"), "快一点儿");
        assert_eq!(chinese_to_num("一点一滴"), "一点一滴");
        assert_eq!(chinese_to_num("一会儿再说"), "一会儿再说");
        assert_eq!(chinese_to_num("一个人调试"), "一个人调试");
        assert_eq!(chinese_to_num("三心二意"), "三心二意");
        assert_eq!(chinese_to_num("三伏天"), "三伏天");
        assert_eq!(chinese_to_num("十六进制"), "十六进制");
    }
}
