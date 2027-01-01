//! Embedded and software engineering spoken-text normalization and token
//! protection for the deterministic Chinese post-processing pipeline.
//!
//! Responsibilities:
//! 1. Classify and protect technical tokens (MCU/IC part numbers, pins/signals,
//!    hexadecimal literals, semantic versions, SMD packages, electrical and
//!    mechanical quantities, and industrial buses/protocols).
//! 2. Normalize spoken engineering forms before generic Chinese ITN runs
//!    (e.g. `"十六进制零叉一F零零"` -> `"十六进制0x1F00"`,
//!    `"v四点零点零"` -> `"v4.0.0"`, `"RS四八五"` -> `"RS-485"`,
//!    `"零四零二封装"` -> `"0402封装"`, `"四层板"` -> `"4层板"`).
//! 3. Normalize digit-gated electrical and mechanical Chinese units after ITN
//!    (e.g. `"3.3伏"` -> `"3.3V"`, `"100纳法"` -> `"100nF"`,
//!    `"4.7千欧"` -> `"4.7kΩ"`, `"0.2毫米"` -> `"0.2mm"`) without false
//!    positives on everyday prose (`"三伏天"`, `"100欧元"`, `"安全"`).

use once_cell::sync::Lazy;
use regex::Regex;

/// Classification of a protected technical/engineering token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineeringTokenKind {
    ChipModel,
    PinOrSignal,
    HexLiteral,
    SemVer,
    SmdPackage,
    ElectricalQuantity,
    BusProtocol,
}

/// Byte span of a recognized technical/engineering token in UTF-8 text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineeringSpan {
    pub start: usize,
    pub end: usize,
    pub kind: EngineeringTokenKind,
}

/// Explicit Chinese engineering units after which even standalone `"一"` or
/// `"两"` should normalize to Arabic digits (`"一微法"` -> `"1uF"`,
/// `"两毫米"` -> `"2mm"`, `"两层板"` -> `"2层板"`).
pub const ENGINEERING_UNIT_PREFIXES: &[&str] = &[
    // Longest first so compound units match before shorter prefixes.
    "兆比特每秒",
    "千比特每秒",
    "分贝毫瓦",
    "吉赫兹",
    "兆赫兹",
    "千赫兹",
    "毫安时",
    "千瓦时",
    "摄氏度",
    "吉字节",
    "兆字节",
    "千字节",
    "吉赫",
    "兆赫",
    "千赫",
    "赫兹",
    "千伏",
    "毫伏",
    "微伏",
    "伏特",
    "安培",
    "安时",
    "毫安",
    "微安",
    "纳安",
    "兆欧",
    "千欧",
    "毫欧",
    "欧姆",
    "毫法",
    "微法",
    "纳法",
    "皮法",
    "法拉",
    "毫亨",
    "微亨",
    "纳亨",
    "亨利",
    "毫秒",
    "微秒",
    "纳秒",
    "皮秒",
    "千瓦",
    "毫瓦",
    "微瓦",
    "瓦特",
    "瓦时",
    "毫米",
    "厘米",
    "微米",
    "纳米",
    "密耳",
    "盎司",
    "分贝",
    "层板",
    "伏",
];

/// Units beginning with `'千'` where `'千'` is an SI kilo-prefix rather than
/// part of the preceding Chinese numeral (e.g. `"四点七千欧"` -> `"4.7"` + `"千欧"`).
pub const KILO_UNIT_PREFIXES: &[&str] = &[
    "千米每小时",
    "千比特每秒",
    "千克",
    "千米",
    "千欧",
    "千赫兹",
    "千赫",
    "千伏",
    "千瓦时",
    "千瓦",
    "千字节",
    "千帕",
    "千牛",
];

/// Characters immediately following `'伏'` that indicate non-voltage prose.
pub const VOLT_BLOCKED_FOLLOWERS: &[char] = &['天', '击', '笔', '案', '兵', '地', '线', '尔'];

const AMP_BLOCKED_FOLLOWERS: &[char] = &[
    '全', '排', '装', '静', '心', '稳', '抚', '慰', '置', '放', '顿', '徽', '康', '宁', '检', '防',
    '保', '眠', '逸', '乐', '好', '分', '抚', '插', '家', '居',
];

const OHM_BLOCKED_FOLLOWERS: &[char] = &['洲', '元', '美', '式', '盟', '亚', '陆', '债', '冠'];

const WATT_BLOCKED_FOLLOWERS: &[char] = &['片', '房', '砾', '斯', '解', '窑', '工', '罐'];

/// Returns `true` when `tail` starts with an explicit engineering unit (with
/// safety checks on single-character `'伏'` so `"三伏天"` is never matched).
pub fn starts_with_engineering_unit(tail: &str) -> Option<&'static str> {
    for &unit in ENGINEERING_UNIT_PREFIXES {
        if let Some(rest) = tail.strip_prefix(unit) {
            if unit == "伏"
                && rest
                    .chars()
                    .next()
                    .is_some_and(|c| VOLT_BLOCKED_FOLLOWERS.contains(&c))
            {
                continue;
            }
            return Some(unit);
        }
    }
    None
}

/// Returns `true` when `tail` starts with a kilo-prefixed unit (`千克`, `千欧`,
/// `千赫兹`, `千伏`, `千瓦`, etc.).
pub fn starts_with_kilo_unit(tail: &str) -> bool {
    KILO_UNIT_PREFIXES.iter().any(|&u| tail.starts_with(u))
}

static TOKEN_PATTERNS: Lazy<Vec<(EngineeringTokenKind, Regex)>> = Lazy::new(|| {
    vec![
        (
            EngineeringTokenKind::HexLiteral,
            Regex::new(r"0[xX][0-9A-Fa-f][0-9A-Fa-f_]*").unwrap(),
        ),
        (
            EngineeringTokenKind::SemVer,
            Regex::new(r"[vV]\d+\.\d+(?:\.\d+)?(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?").unwrap(),
        ),
        (
            EngineeringTokenKind::ChipModel,
            Regex::new(
                r"(?:STM32[A-Z0-9-]+|ESP32(?:-[A-Z0-9]+)?|ESP8266|MSPM0[A-Z0-9]+|CH32[A-Z0-9]+|GD32[A-Z0-9]+|NRF5[0-9A-Z]+|RP2040|RP2350|ATmega[0-9A-Z]+|ATtiny[0-9A-Z]+|LAN8720[A-Z0-9]*|PN532|W25Q[0-9A-Z]+|AT24C[0-9A-Z]+|AMS1117(?:-[0-9.]+)?|LM[0-9]{3,4}[A-Z0-9-]*|TPS[0-9]{4,5}[A-Z0-9-]*|SMBJ[0-9]+[A-Z]+|CH340[A-Z]?|CP210[0-9]|FT232[A-Z]*|MAX485|SP3485|SN65HVD[0-9]+|TJA105[0-9]|MPU6050|ICM[0-9]{4,5}|BME280|SHT[0-9]{2})",
            )
            .unwrap(),
        ),
        (
            EngineeringTokenKind::BusProtocol,
            Regex::new(
                r"(?:RS-?(?:485|232|422)|CAN-?FD|CAN[0-9]|QSPI[0-9]?|SPI[0-9]|I2C[0-9]|I2S[0-9]?|LPUART[0-9]|USART[0-9]|UART[0-9]|USB-?C|USB[0-9]+(?:\.[0-9]+)?|Modbus(?:-?(?:RTU|TCP|ASCII))?|JTAG|SWD|RMII|SDIO|Wi-?Fi[0-9]*)",
            )
            .unwrap(),
        ),
        (
            EngineeringTokenKind::ElectricalQuantity,
            Regex::new(
                r"(?:[+-±])?\d+(?:\.\d+)?(?:kV|mV|uV|µV|μV|VAC|VDC|V|mAh|Ah|mA|uA|µA|μA|nA|A|MΩ|kΩ|mΩ|Ω|Ω|mF|uF|µF|μF|nF|pF|mH|uH|µH|μH|nH|GHz|MHz|kHz|Hz|kWh|Wh|kW|mW|uW|W|ms|us|µs|μs|ns|ps|mm|cm|um|µm|μm|nm|mil|oz|dBm|dB|Mbps|kbps|bps|GB|MB|KB|℃|%)",
            )
            .unwrap(),
        ),
        (
            EngineeringTokenKind::PinOrSignal,
            Regex::new(
                r"(?:GPIO_?[0-9]{1,2}|P[A-K](?:1[0-5]|[0-9])|ADC[0-9](?:_IN[0-9]+)?|DAC[0-9]|TIM[0-9]{1,2}(?:_CH[1-4])?|DMA[0-9](?:_CH[0-9]+)?|PWM[0-9]*|BOOT[01]|NRST|SWDIO|SWCLK|VCAP_[12]|VSSA|VDDA|VDD|VCC|GND|3V3|1V8|5V0|TXD[0-9]?|RXD[0-9]?|SCL[0-9]?|SDA[0-9]?|MISO[0-9]?|MOSI[0-9]?|SCK[0-9]?|CS_?N?[0-9]?)",
            )
            .unwrap(),
        ),
        (
            EngineeringTokenKind::SmdPackage,
            Regex::new(
                r"(?:SOT-?23(?:-\d+)?|SOIC-\d+|TSSOP-\d+|SOP-\d+|QFN-?\d+|LQFP-?\d+|TQFP-?\d+|BGA-?\d+|DFN\d+|TO-?220|TO-?252|0201|0402|0603|0805|1206|1210|2010|2512)",
            )
            .unwrap(),
        ),
    ]
});

fn is_ascii_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn has_clean_token_boundaries(text: &str, start: usize, end: usize) -> bool {
    let left_ok = text[..start]
        .chars()
        .next_back()
        .is_none_or(|c| !is_ascii_ident_char(c));
    let right_ok = text[end..]
        .chars()
        .next()
        .is_none_or(|c| !is_ascii_ident_char(c));
    left_ok && right_ok
}

/// Locates and classifies non-overlapping protected technical/engineering spans
/// in `text`, resolving overlapping matches deterministically by longest span
/// first and then earlier start offset.
pub fn find_protected_tokens(text: &str) -> Vec<EngineeringSpan> {
    if text.is_empty() {
        return Vec::new();
    }

    let mut candidates: Vec<(usize, usize, usize, EngineeringTokenKind)> = Vec::new();
    for (priority, (kind, re)) in TOKEN_PATTERNS.iter().enumerate() {
        for m in re.find_iter(text) {
            if !has_clean_token_boundaries(text, m.start(), m.end()) {
                continue;
            }
            // Guard 4-digit SMD package codes when preceded by a decimal point
            // or hyphen that makes them part of a date/version/number.
            if *kind == EngineeringTokenKind::SmdPackage
                && m.as_str().chars().all(|c| c.is_ascii_digit())
            {
                let prev = text[..m.start()].chars().next_back();
                let next = text[m.end()..].chars().next();
                if matches!(prev, Some('.' | '-' | ':')) || matches!(next, Some('.' | '-' | ':')) {
                    continue;
                }
            }
            candidates.push((m.start(), m.end(), priority, *kind));
        }
    }

    // Prefer longer span first, then higher pattern priority, then earlier start.
    candidates.sort_by(|a, b| {
        (b.1 - b.0)
            .cmp(&(a.1 - a.0))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut selected: Vec<EngineeringSpan> = Vec::new();
    for (start, end, _, kind) in candidates {
        if selected.iter().any(|s| start < s.end && end > s.start) {
            continue;
        }
        selected.push(EngineeringSpan { start, end, kind });
    }
    selected.sort_by_key(|s| s.start);
    selected
}

/// Returns `true` when `text` contains at least one recognized protected
/// technical/engineering token.
pub fn contains_protected_token(text: &str) -> bool {
    !find_protected_tokens(text).is_empty()
}

fn spoken_hex_digit(c: char) -> Option<char> {
    match c {
        '零' | '0' => Some('0'),
        '一' | '幺' | '1' => Some('1'),
        '二' | '两' | '2' => Some('2'),
        '三' | '3' => Some('3'),
        '四' | '4' => Some('4'),
        '五' | '5' => Some('5'),
        '六' | '6' => Some('6'),
        '七' | '7' => Some('7'),
        '八' | '8' => Some('8'),
        '九' | '9' => Some('9'),
        'a'..='f' | 'A'..='F' => Some(c.to_ascii_uppercase()),
        _ => None,
    }
}

/// Normalizes spoken hexadecimal literals such as:
/// - `"十六进制零叉一F零零"` -> `"十六进制0x1F00"`
/// - `"零叉一F零零"` -> `"0x1F00"`
/// - `"零X零零ff"` -> `"0x00FF"`
/// - `"0叉1F零零"` -> `"0x1F00"`
/// - `"零叉 1 F 0 0"` -> `"0x1F00"`
pub fn normalize_spoken_hex(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(text.len());
    let mut pos = 0usize;

    while pos < text.len() {
        let rest = &text[pos..];
        let prefix_len = if rest.starts_with("零叉") {
            "零叉".len()
        } else if rest.starts_with("零x") || rest.starts_with("零X") {
            '零'.len_utf8() + 1
        } else if rest.starts_with("0叉") {
            1 + '叉'.len_utf8()
        } else {
            0
        };

        let left_ok = text[..pos]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ascii_ident_char(c));

        if prefix_len > 0 && left_ok {
            let mut cursor = pos + prefix_len;
            let mut digits = String::new();
            let mut last_digit_end = cursor;

            while cursor < text.len() {
                let ch = text[cursor..].chars().next().unwrap();
                if let Some(hex_d) = spoken_hex_digit(ch) {
                    // Reject ASCII letters that are clearly part of a longer
                    // non-hex word (e.g. "零叉bus" -> 'b' followed by 'u').
                    let next_pos = cursor + ch.len_utf8();
                    if ch.is_ascii_alphabetic() {
                        if let Some(nc) = text[next_pos..].chars().next() {
                            if nc.is_ascii_alphabetic() && spoken_hex_digit(nc).is_none() {
                                digits.clear();
                                break;
                            }
                        }
                    }
                    digits.push(hex_d);
                    cursor = next_pos;
                    last_digit_end = cursor;
                } else if ch == ' ' {
                    // Allow single-space separation only when another hex digit follows.
                    let next_pos = cursor + 1;
                    if let Some(nc) = text[next_pos..].chars().next() {
                        if spoken_hex_digit(nc).is_some() {
                            cursor = next_pos;
                            continue;
                        }
                    }
                    break;
                } else if ch == '_' && !digits.is_empty() {
                    let next_pos = cursor + 1;
                    if text[next_pos..]
                        .chars()
                        .next()
                        .is_some_and(|nc| spoken_hex_digit(nc).is_some())
                    {
                        digits.push('_');
                        cursor = next_pos;
                        continue;
                    }
                    break;
                } else {
                    break;
                }
            }

            // Ensure the trailing character doesn't glue into a non-hex ASCII word.
            let right_ok = text[last_digit_end..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphabetic());

            if !digits.is_empty() && right_ok {
                out.push_str("0x");
                out.push_str(&digits);
                pos = last_digit_end;
                continue;
            }
        }

        let ch = rest.chars().next().unwrap();
        out.push(ch);
        pos += ch.len_utf8();
    }

    out
}

fn parse_spoken_version_segment(seg: &str) -> Option<String> {
    if seg.is_empty() {
        return None;
    }
    if seg.chars().all(|c| c.is_ascii_digit()) {
        return Some(seg.to_string());
    }
    if seg.chars().all(|c| {
        matches!(
            c,
            '零' | '幺' | '一' | '二' | '两' | '三' | '四' | '五' | '六' | '七' | '八' | '九'
        )
    }) {
        let ascii: String = seg
            .chars()
            .map(|c| match c {
                '零' => '0',
                '幺' | '一' => '1',
                '二' | '两' => '2',
                '三' => '3',
                '四' => '4',
                '五' => '5',
                '六' => '6',
                '七' => '7',
                '八' => '8',
                '九' => '9',
                _ => '0',
            })
            .collect();
        return Some(ascii);
    }
    // Simple tens like "十" -> 10, "十二" -> 12, "二十" -> 20, "二十三" -> 23.
    let mut val = 0u64;
    let mut temp = 0u64;
    for c in seg.chars() {
        match c {
            '十' => {
                temp = if temp == 0 { 10 } else { temp * 10 };
            }
            '零' => {}
            '一' => temp += 1,
            '二' | '两' => temp += 2,
            '三' => temp += 3,
            '四' => temp += 4,
            '五' => temp += 5,
            '六' => temp += 6,
            '七' => temp += 7,
            '八' => temp += 8,
            '九' => temp += 9,
            _ => return None,
        }
    }
    val += temp;
    Some(val.to_string())
}

static SPOKEN_SEMVER_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"([vV])([零幺一二两三四五六七八九十0-9]+)(?:点|\.)([零幺一二两三四五六七八九十0-9]+)(?:(?:点|\.)([零幺一二两三四五六七八九十0-9]+))?",
    )
    .unwrap()
});

/// Normalizes spoken semantic versions such as `"v四点零点零"` -> `"v4.0.0"`,
/// `"V一点三点二"` -> `"V1.3.2"`.
pub fn normalize_spoken_versions(text: &str) -> String {
    if text.is_empty() || (!text.contains('v') && !text.contains('V')) {
        return text.to_string();
    }

    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;

    for caps in SPOKEN_SEMVER_RE.captures_iter(text) {
        let m = caps.get(0).unwrap();
        let left_ok = text[..m.start()]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ascii_ident_char(c));
        // Skip already-ASCII versions so we don't churn unnecessarily.
        let has_cn = m.as_str().chars().any(|c| !c.is_ascii());
        if !left_ok || !has_cn {
            continue;
        }
        let prefix = caps.get(1).unwrap().as_str();
        let Some(major) = parse_spoken_version_segment(caps.get(2).unwrap().as_str()) else {
            continue;
        };
        let Some(minor) = parse_spoken_version_segment(caps.get(3).unwrap().as_str()) else {
            continue;
        };
        let patch = match caps.get(4) {
            Some(p) => match parse_spoken_version_segment(p.as_str()) {
                Some(v) => Some(v),
                None => continue,
            },
            None => None,
        };

        out.push_str(&text[last..m.start()]);
        out.push_str(prefix);
        out.push_str(&major);
        out.push('.');
        out.push_str(&minor);
        if let Some(patch) = patch {
            out.push('.');
            out.push_str(&patch);
        }
        last = m.end();
    }

    out.push_str(&text[last..]);
    out
}

static SPOKEN_RS_BUS_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)RS\s*(?:四百八十五|四八五|二百三十二|二三二|四百二十二|四二二)").unwrap()
});

static SPOKEN_CAN_FD_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(?-u:\b)CAN\s+FD(?-u:\b)").unwrap());

static SPOKEN_I2C_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)I(?:平方|方)C").unwrap());

static SPOKEN_ESP32_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)ESP(?:三十二|三二|32)\s*-?\s*([PSC])([零幺一二三四五六七八九0-9])").unwrap()
});

static SPOKEN_STM32_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)STM(?:三十二|三二)").unwrap());

static SPOKEN_PERIPH_INDEX_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(QSPI|LPUART|USART|UART|SPI|I2C|I2S|CAN|ADC|DAC|TIM|DMA|PWM|GPIO|BOOT)([零幺一二三四五六七八九十]{1,3})",
    )
    .unwrap()
});

static SPOKEN_PORT_PIN_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(P[A-K])([零幺一二三四五六七八九十]{1,3})").unwrap());

static SPOKEN_SMD_PACKAGE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(零二零一|零四零二|零六零三|零八零五|一二零六|幺二零六|一二一零|二零一零|二五一二)(封装|电阻|电容|电感|磁珠|贴片|焊盘|料号|尺寸)",
    )
    .unwrap()
});

static SPOKEN_PCB_LAYER_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(两|二|四|六|八|十|十二|十四|十六)(层板)").unwrap());

const ONE_CLASSIFIER_BLOCKLIST: &[char] = &[
    '个', '下', '直', '般', '起', '定', '样', '会', '些', '点', '边', '面', '切', '向', '贯', '概',
    '律', '味', '并', '举', '连', '齐', '时', '早', '来', '次', '种', '套', '路', '条', '组', '根',
    '颗', '块', '片', '台', '份', '批', '遍', '轮', '步',
];

fn parse_small_index(cn: &str, max_val: u32) -> Option<u32> {
    let val = match cn {
        "零" => 0,
        "一" | "幺" => 1,
        "二" => 2,
        "三" => 3,
        "四" => 4,
        "五" => 5,
        "六" => 6,
        "七" => 7,
        "八" => 8,
        "九" => 9,
        "十" => 10,
        "十一" => 11,
        "十二" => 12,
        "十三" => 13,
        "十四" => 14,
        "十五" => 15,
        "十六" => 16,
        "十七" => 17,
        "十八" => 18,
        "十九" => 19,
        "二十" => 20,
        _ => {
            // Support digit-by-digit two-digit GPIO numbers like "一二" -> 12, "三二" -> 32.
            let chars: Vec<char> = cn.chars().collect();
            if chars.len() == 2 {
                let d1 = match chars[0] {
                    '一' | '幺' => 1,
                    '二' => 2,
                    '三' => 3,
                    '四' => 4,
                    '五' => 5,
                    '六' => 6,
                    '七' => 7,
                    '八' => 8,
                    '九' => 9,
                    _ => return None,
                };
                let d2 = match chars[1] {
                    '零' => 0,
                    '一' | '幺' => 1,
                    '二' => 2,
                    '三' => 3,
                    '四' => 4,
                    '五' => 5,
                    '六' => 6,
                    '七' => 7,
                    '八' => 8,
                    '九' => 9,
                    _ => return None,
                };
                d1 * 10 + d2
            } else {
                return None;
            }
        }
    };
    (val <= max_val).then_some(val)
}

fn replace_periph_indices(text: &str, re: &Regex, max_val: u32) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;

    for caps in re.captures_iter(text) {
        let m = caps.get(0).unwrap();
        let left_ok = text[..m.start()]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ascii_ident_char(c));
        if !left_ok {
            continue;
        }
        let prefix = caps.get(1).unwrap().as_str();
        let num_cn = caps.get(2).unwrap().as_str();
        let next_char = text[m.end()..].chars().next();

        // Protect prose collocations like "SPI一个接口", "I2C一直报错", "PA一下".
        if num_cn == "一" && next_char.is_some_and(|c| ONE_CLASSIFIER_BLOCKLIST.contains(&c)) {
            continue;
        }
        let limit = match prefix {
            "GPIO" => 48,
            "BOOT" => 1,
            _ => max_val,
        };
        let Some(val) = parse_small_index(num_cn, limit) else {
            continue;
        };

        out.push_str(&text[last..m.start()]);
        out.push_str(prefix);
        out.push_str(&val.to_string());
        last = m.end();
    }

    out.push_str(&text[last..]);
    out
}

/// Pre-ITN spoken engineering normalization covering hex literals, semantic
/// versions, industrial buses/MCUs/pins, SMD package codes, and PCB layer counts.
pub fn normalize_spoken_engineering(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }

    let mut out = normalize_spoken_hex(text);
    out = normalize_spoken_versions(&out);

    out = SPOKEN_I2C_RE.replace_all(&out, "I2C").into_owned();
    out = SPOKEN_CAN_FD_RE.replace_all(&out, "CAN-FD").into_owned();
    out = SPOKEN_RS_BUS_RE
        .replace_all(&out, |caps: &regex::Captures| {
            let s = caps.get(0).unwrap().as_str();
            if s.contains('八') {
                "RS-485"
            } else if s.contains('三') {
                "RS-232"
            } else {
                "RS-422"
            }
        })
        .into_owned();

    out = SPOKEN_ESP32_RE
        .replace_all(&out, |caps: &regex::Captures| {
            let letter = caps.get(1).unwrap().as_str().to_ascii_uppercase();
            let digit_str = caps.get(2).unwrap().as_str();
            let digit = match digit_str {
                "零" => "0",
                "一" | "幺" => "1",
                "二" => "2",
                "三" => "3",
                "四" => "4",
                "五" => "5",
                "六" => "6",
                "七" => "7",
                "八" => "8",
                "九" => "9",
                other => other,
            };
            format!("ESP32-{letter}{digit}")
        })
        .into_owned();

    out = SPOKEN_STM32_RE.replace_all(&out, "STM32").into_owned();
    out = replace_periph_indices(&out, &SPOKEN_PERIPH_INDEX_RE, 20);
    out = replace_periph_indices(&out, &SPOKEN_PORT_PIN_RE, 15);

    out = SPOKEN_SMD_PACKAGE_RE
        .replace_all(&out, |caps: &regex::Captures| {
            let code = match caps.get(1).unwrap().as_str() {
                "零二零一" => "0201",
                "零四零二" => "0402",
                "零六零三" => "0603",
                "零八零五" => "0805",
                "一二零六" | "幺二零六" => "1206",
                "一二一零" => "1210",
                "二零一零" => "2010",
                "二五一二" => "2512",
                other => other,
            };
            let noun = caps.get(2).unwrap().as_str();
            format!("{code}{noun}")
        })
        .into_owned();

    out = SPOKEN_PCB_LAYER_RE
        .replace_all(&out, |caps: &regex::Captures| {
            let num = match caps.get(1).unwrap().as_str() {
                "两" | "二" => "2",
                "四" => "4",
                "六" => "6",
                "八" => "8",
                "十" => "10",
                "十二" => "12",
                "十四" => "14",
                "十六" => "16",
                other => other,
            };
            let noun = caps.get(2).unwrap().as_str();
            format!("{num}{noun}")
        })
        .into_owned();

    out
}

struct UnitRule {
    cn: &'static str,
    symbol: &'static str,
    blocked_followers: &'static [char],
}

/// Ordered longest-first so compound units always win over single-char units.
const DIGIT_GATED_UNITS: &[UnitRule] = &[
    UnitRule {
        cn: "兆比特每秒",
        symbol: "Mbps",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "千比特每秒",
        symbol: "kbps",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "分贝毫瓦",
        symbol: "dBm",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "吉赫兹",
        symbol: "GHz",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "兆赫兹",
        symbol: "MHz",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "千赫兹",
        symbol: "kHz",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "毫安时",
        symbol: "mAh",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "千瓦时",
        symbol: "kWh",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "摄氏度",
        symbol: "℃",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "吉字节",
        symbol: "GB",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "兆字节",
        symbol: "MB",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "千字节",
        symbol: "KB",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "吉赫",
        symbol: "GHz",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "兆赫",
        symbol: "MHz",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "千赫",
        symbol: "kHz",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "赫兹",
        symbol: "Hz",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "千伏",
        symbol: "kV",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "毫伏",
        symbol: "mV",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "微伏",
        symbol: "uV",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "伏特",
        symbol: "V",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "安培",
        symbol: "A",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "安时",
        symbol: "Ah",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "毫安",
        symbol: "mA",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "微安",
        symbol: "uA",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "纳安",
        symbol: "nA",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "兆欧",
        symbol: "MΩ",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "千欧",
        symbol: "kΩ",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "毫欧",
        symbol: "mΩ",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "欧姆",
        symbol: "Ω",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "毫法",
        symbol: "mF",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "微法",
        symbol: "uF",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "纳法",
        symbol: "nF",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "皮法",
        symbol: "pF",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "法拉",
        symbol: "F",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "毫亨",
        symbol: "mH",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "微亨",
        symbol: "uH",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "纳亨",
        symbol: "nH",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "亨利",
        symbol: "H",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "毫秒",
        symbol: "ms",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "微秒",
        symbol: "us",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "纳秒",
        symbol: "ns",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "皮秒",
        symbol: "ps",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "千瓦",
        symbol: "kW",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "毫瓦",
        symbol: "mW",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "微瓦",
        symbol: "uW",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "瓦特",
        symbol: "W",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "瓦时",
        symbol: "Wh",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "毫米",
        symbol: "mm",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "厘米",
        symbol: "cm",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "微米",
        symbol: "um",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "纳米",
        symbol: "nm",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "密耳",
        symbol: "mil",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "盎司",
        symbol: "oz",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "分贝",
        symbol: "dB",
        blocked_followers: &[],
    },
    UnitRule {
        cn: "伏",
        symbol: "V",
        blocked_followers: VOLT_BLOCKED_FOLLOWERS,
    },
    UnitRule {
        cn: "安",
        symbol: "A",
        blocked_followers: AMP_BLOCKED_FOLLOWERS,
    },
    UnitRule {
        cn: "欧",
        symbol: "Ω",
        blocked_followers: OHM_BLOCKED_FOLLOWERS,
    },
    UnitRule {
        cn: "瓦",
        symbol: "W",
        blocked_followers: WATT_BLOCKED_FOLLOWERS,
    },
];

/// Post-ITN digit-gated normalization of Chinese electrical, RF, and mechanical
/// units (e.g. `"3.3伏"` -> `"3.3V"`, `"100纳法"` -> `"100nF"`,
/// `"4.7千欧"` -> `"4.7kΩ"`, `"0.2毫米"` -> `"0.2mm"`).
///
/// Never rewrites bare words without a leading number and guards single-char
/// units (`伏`/`安`/`欧`/`瓦`) against everyday words (`三伏天`, `100欧元`, `安全`).
pub fn normalize_engineering_units(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }

    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut pos = 0usize;

    while pos < text.len() {
        if bytes[pos].is_ascii_digit() {
            // Do not attach units to digits that are embedded inside an ASCII
            // identifier/token like "STM32", "0x1F00", or "v4.0.0".
            let prev = text[..pos].chars().next_back();
            let embedded_in_ident = prev.is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
            let mut end = pos;
            while end < text.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end + 1 < text.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit() {
                end += 1;
                while end < text.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
            }
            out.push_str(&text[pos..end]);
            pos = end;

            if !embedded_in_ident && pos < text.len() {
                let tail = &text[pos..];
                for rule in DIGIT_GATED_UNITS {
                    if let Some(after) = tail.strip_prefix(rule.cn) {
                        let blocked = after
                            .chars()
                            .next()
                            .is_some_and(|c| rule.blocked_followers.contains(&c));
                        if !blocked {
                            out.push_str(rule.symbol);
                            pos += rule.cn.len();
                            if after.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                                out.push(' ');
                            }
                            break;
                        }
                    }
                }
            }
            continue;
        }

        let ch = text[pos..].chars().next().unwrap();
        out.push(ch);
        pos += ch.len_utf8();
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zh_pipeline::{apply_with_rules, rules};
    use std::time::Instant;

    fn run_pipeline(input: &str) -> String {
        let empty = rules::CompiledRules::default();
        apply_with_rules(input, true, true, true, &[], &empty)
    }

    #[test]
    fn classifies_protected_engineering_tokens() {
        let sample = "主控STM32F407ZET6与ESP32-P4通过SPI1/I2C1/RS-485/CAN-FD连接PA9，地址0x1F00，供电3.3V，贴100nF与4.7kΩ的0402器件，版本v4.0.0，良率100%。";
        let spans = find_protected_tokens(sample);
        let extracted: Vec<(&str, EngineeringTokenKind)> = spans
            .iter()
            .map(|s| (&sample[s.start..s.end], s.kind))
            .collect();

        assert!(contains_protected_token(sample));
        assert!(!contains_protected_token(
            "今天天气不错，我们一起讨论一下方案。"
        ));
        assert!(extracted.contains(&("STM32F407ZET6", EngineeringTokenKind::ChipModel)));
        assert!(extracted.contains(&("ESP32-P4", EngineeringTokenKind::ChipModel)));
        assert!(extracted.contains(&("SPI1", EngineeringTokenKind::BusProtocol)));
        assert!(extracted.contains(&("I2C1", EngineeringTokenKind::BusProtocol)));
        assert!(extracted.contains(&("RS-485", EngineeringTokenKind::BusProtocol)));
        assert!(extracted.contains(&("CAN-FD", EngineeringTokenKind::BusProtocol)));
        assert!(extracted.contains(&("PA9", EngineeringTokenKind::PinOrSignal)));
        assert!(extracted.contains(&("0x1F00", EngineeringTokenKind::HexLiteral)));
        assert!(extracted.contains(&("3.3V", EngineeringTokenKind::ElectricalQuantity)));
        assert!(extracted.contains(&("100nF", EngineeringTokenKind::ElectricalQuantity)));
        assert!(extracted.contains(&("4.7kΩ", EngineeringTokenKind::ElectricalQuantity)));
        assert!(extracted.contains(&("0402", EngineeringTokenKind::SmdPackage)));
        assert!(extracted.contains(&("v4.0.0", EngineeringTokenKind::SemVer)));
        assert!(extracted.contains(&("100%", EngineeringTokenKind::ElectricalQuantity)));
    }

    #[test]
    fn spoken_hex_and_semver_unit_tests() {
        assert_eq!(
            normalize_spoken_hex("十六进制零叉一F零零"),
            "十六进制0x1F00"
        );
        assert_eq!(
            normalize_spoken_hex("寄存器地址零叉零零ff"),
            "寄存器地址0x00FF"
        );
        assert_eq!(
            normalize_spoken_hex("基地址0叉2000_0000"),
            "基地址0x2000_0000"
        );
        assert_eq!(normalize_spoken_hex("零叉 1 F 0 0"), "0x1F00");
        assert_eq!(normalize_spoken_hex("零叉路口左转"), "零叉路口左转");
        assert_eq!(normalize_spoken_hex("零叉bus不改"), "零叉bus不改");

        assert_eq!(
            normalize_spoken_versions("发布v四点零点零固件"),
            "发布v4.0.0固件"
        );
        assert_eq!(
            normalize_spoken_versions("升级到V一点三点二"),
            "升级到V1.3.2"
        );
        assert_eq!(
            normalize_spoken_versions("驱动v零点一零点三"),
            "驱动v0.10.3"
        );
        assert_eq!(
            normalize_spoken_versions("已经v4.0.0不变"),
            "已经v4.0.0不变"
        );
    }

    #[test]
    fn regression_corpus_over_100_engineering_and_everyday_cases() {
        let cases: &[(&str, &str)] = &[
            // --- 1. Voltage / Current / Power (1..16) ---
            ("供电三点三伏", "供电 3.3V"),
            ("核心电压一点八伏", "核心电压 1.8V"),
            ("输入二十四伏直流", "输入 24V 直流"),
            ("交流二百二十伏强电", "交流 220V 强电"),
            ("电压五伏特稳定", "电压 5V 稳定"),
            ("纹波小于二十毫伏", "纹波小于 20mV"),
            ("噪声五十微伏以内", "噪声 50uV 以内"),
            ("耐压二千伏隔离", "耐压 2kV 隔离"),
            ("耐压二点五千伏", "耐压 2.5kV"),
            ("单伏基准一伏输出", "单伏基准 1V 输出"),
            ("双路两伏偏置", "双路 2V 偏置"),
            ("峰值电流两安培", "峰值电流 2A"),
            ("持续电流五安输出", "持续电流 5A 输出"),
            ("静态功耗十五微安", "静态功耗 15uA"),
            ("工作电流一百二十毫安", "工作电流 120mA"),
            ("功耗三点五毫瓦", "功耗 3.5mW"),
            // --- 2. Resistance / Capacitance / Inductance (17..32) ---
            ("上拉电阻四点七千欧", "上拉电阻 4.7kΩ"),
            ("下拉十千欧电阻", "下拉 10kΩ 电阻"),
            ("采样电阻十毫欧", "采样电阻 10mΩ"),
            ("绝缘电阻一百兆欧", "绝缘电阻 100MΩ"),
            ("特征阻抗五十欧姆", "特征阻抗 50Ω"),
            ("匹配电阻一百欧", "匹配电阻 100Ω"),
            ("去耦电容一百纳法", "去耦电容 100nF"),
            ("滤波电容十微法", "滤波电容 10uF"),
            ("起振电容二十二皮法", "起振电容 22pF"),
            ("一颗一微法电容", "一颗 1uF 电容"),
            ("并联两微法储能", "并联 2uF 储能"),
            ("功率电感十微亨", "功率电感 10uH"),
            ("共模电感四点七毫亨", "共模电感 4.7mH"),
            ("射频电感二十二纳亨", "射频电感 22nH"),
            ("电阻4.7kΩ和100nF电容", "电阻 4.7kΩ 和 100nF 电容"),
            ("阻抗50Ω匹配走线", "阻抗 50Ω 匹配走线"),
            // --- 3. Frequency / Timing / RF / Data (33..46) ---
            ("主频一百六十八兆赫兹", "主频 168MHz"),
            ("外部晶振八兆赫", "外部晶振 8MHz"),
            ("低速晶振三十二点七六八千赫兹", "低速晶振 32.768kHz"),
            ("无线频段二点四吉赫兹", "无线频段 2.4GHz"),
            ("定时器一百赫兹中断", "定时器 100Hz 中断"),
            ("防抖延迟二十毫秒", "防抖延迟 20ms"),
            ("脉宽五百微秒", "脉宽 500us"),
            ("上升时间十纳秒", "上升时间 10ns"),
            ("抖动五十皮秒", "抖动 50ps"),
            ("发射功率二十发分贝毫瓦", "发射功率20发分贝毫瓦"),
            ("发射功率二十二分贝毫瓦", "发射功率 22dBm"),
            ("衰减六分贝", "衰减 6dB"),
            ("内存五百一十二千字节", "内存 512KB"),
            ("存储十六兆字节", "存储 16MB"),
            // --- 4. PCB / Mechanical / Packages / Layers (47..62) ---
            ("采用零四零二封装", "采用0402封装"),
            ("选用零六零三电阻", "选用0603电阻"),
            ("贴零八零五电容", "贴0805电容"),
            ("换一二零六磁珠", "换1206磁珠"),
            ("超小零二零一贴片", "超小0201贴片"),
            ("板子做四层板", "板子做4层板"),
            ("打样两层板即可", "打样2层板即可"),
            ("高速走六层板", "高速走6层板"),
            ("过孔内径零点二毫米", "过孔内径 0.2mm"),
            ("板厚一点六毫米", "板厚 1.6mm"),
            ("间距两毫米爬电", "间距 2mm 爬电"),
            ("走线宽十密耳", "走线宽 10mil"),
            ("内层铜厚零点五盎司", "内层铜厚 0.5oz"),
            ("外层铜厚一盎司", "外层铜厚 1oz"),
            ("精度五微米", "精度 5um"),
            ("波长八百五十纳米", "波长 850nm"),
            // --- 5. Hex / Versions / Chips / Pins / Buses (63..84) ---
            ("写入十六进制零叉一F零零", "写入十六进制 0x1F00"),
            ("偏移地址零叉零零FF", "偏移地址 0x00FF"),
            ("固件基址零叉零八零零零零零零", "固件基址 0x08000000"),
            ("校验和0x1F00正确", "校验和 0x1F00 正确"),
            ("发布v四点零点零版本", "发布 v4.0.0 版本"),
            ("升级V一点三点二固件", "升级 V1.3.2 固件"),
            ("检查v4.0.0发布说明", "检查 v4.0.0 发布说明"),
            ("主控用STM32F407ZET6芯片", "主控用 STM32F407ZET6 芯片"),
            ("协处理器用ESP32-P4模组", "协处理器用 ESP32-P4 模组"),
            ("换成ESP三二P四测试", "换成 ESP32-P4 测试"),
            ("换成ESP三二S三开发板", "换成 ESP32-S3 开发板"),
            ("烧录STM三二固件", "烧录 STM32 固件"),
            ("接在PA九和PB十二引脚", "接在 PA9 和 PB12 引脚"),
            ("禁用GPIO十二上拉", "禁用 GPIO12 上拉"),
            ("连接PC十三指示灯", "连接 PC13 指示灯"),
            ("开启SPI一和I2C一外设", "开启 SPI1 和 I2C1 外设"),
            ("启用I方C二总线", "启用 I2C2 总线"),
            ("接入RS四八五与RS二三二接口", "接入 RS-485 与 RS-232 接口"),
            ("升级CAN FD收发器", "升级 CAN-FD 收发器"),
            ("支持SPI1/I2C1/RS-485/CAN-FD通信", "支持 SPI1/I2C1/RS-485/CAN-FD 通信"),
            ("保留BOOT零下拉和SWDIO调试口", "保留 BOOT0 下拉和 SWDIO 调试口"),
            ("温度负四十摄氏度到八十五摄氏度", "温度 -40℃ 到 85℃"),
            // --- 6. Everyday speech & false-positive guards (85..108) ---
            ("等一会儿再发", "等一会儿再发"),
            ("一个人完成调试", "一个人完成调试"),
            ("做事不能三心二意", "做事不能三心二意"),
            ("三伏天注意防暑", "三伏天注意防暑"),
            ("花了两百欧元买仪器", "花了200欧元买仪器"),
            ("确保系统安全稳定", "确保系统安全稳定"),
            ("安排一下明天的会议", "安排一下明天的会议"),
            ("这是一项通用方案", "这是一项通用方案"),
            ("还有两个问题待确认", "还有两个问题待确认"),
            ("快一点儿回来", "快一点儿回来"),
            ("一点一滴积累经验", "一点一滴积累经验"),
            ("我们一起讨论一下", "我们一起讨论一下"),
            ("乱七八糟的线束", "乱七八糟的线束"),
            ("十有八九是接触不良", "十有八九是接触不良"),
            ("百分之百通过测试", "百分之百通过测试"),
            ("达成100%测试覆盖率", "达成100%测试覆盖率"),
            ("十四五规划重点项目", "十四五规划重点项目"),
            ("二进制和十六进制转换", "二进制和十六进制转换"),
            ("八进制和十进制表示", "八进制和十进制表示"),
            ("SPI一个接口就够了", "SPI 一个接口就够了"),
            ("I2C一直报超时错误", "I2C 一直报超时错误"),
            ("一举两得的好办法", "一举两得的好办法"),
            ("万无一失才能上线", "万无一失才能上线"),
            ("周一到周五正常上班", "周一到周五正常上班"),
            // --- 7. Mixed engineering dictation sentences & punctuation (109..116) ---
            (
                "用STM32F407ZET6驱动四层板，供电三点三伏，去耦电容一百纳法，上拉四点七千欧，封装零四零二，句号",
                "用 STM32F407ZET6 驱动4层板，供电 3.3V，去耦电容 100nF，上拉 4.7kΩ，封装0402。",
            ),
            (
                "ESP32-P4读取十六进制零叉一F零零寄存器，版本v四点零点零，线宽零点二毫米。",
                "ESP32-P4 读取十六进制 0x1F00 寄存器，版本 v4.0.0，线宽 0.2mm。",
            ),
            (
                "一个人等一会儿再测，不要三心二意，先确认3.3V和100nF正常。",
                "一个人等一会儿再测，不要三心二意，先确认 3.3V 和 100nF 正常。",
            ),
            (
                "通过SPI1和I2C1采集数据，经RS-485与CAN-FD上报，良率100%。",
                "通过 SPI1 和 I2C1 采集数据，经 RS-485 与 CAN-FD 上报，良率100%。",
            ),
            (
                "精度±1%以内，工作温度-40℃至+85℃，电池五千毫安时。",
                "精度±1%以内，工作温度 -40℃ 至 +85℃，电池 5000mAh。",
            ),
            (
                "执行cargo test --release，检查v4.0.0的0x1F00偏移量",
                "执行 cargo test --release，检查 v4.0.0 的 0x1F00 偏移量",
            ),
            (
                "第一行STM32F407ZET6供电三点三伏\n第二行ESP32-P4贴一百纳法零四零二封装",
                "第一行 STM32F407ZET6 供电 3.3V\n第2行 ESP32-P4 贴 100nF 0402 封装",
            ),
            (
                "日期2027-01-01，编号0402，电阻4.7kΩ，电容100nF。",
                "日期2027-01-01，编号0402，电阻 4.7kΩ，电容 100nF。",
            ),
        ];

        assert!(
            cases.len() >= 100,
            "regression suite must cover at least 100 corpus cases, got {}",
            cases.len()
        );

        for (idx, (input, expected)) in cases.iter().enumerate() {
            let actual = run_pipeline(input);
            assert_eq!(actual, *expected, "case #{idx} failed for input: {input:?}");
            // Pipeline must be idempotent on normalized engineering outputs.
            let second_pass = run_pipeline(&actual);
            assert_eq!(
                second_pass, actual,
                "case #{idx} is not idempotent: first={actual:?}, second={second_pass:?}"
            );
        }
    }

    #[test]
    fn handles_empty_whitespace_multiline_and_long_stress_inputs() {
        assert_eq!(run_pipeline(""), "");
        assert_eq!(run_pipeline("   \t  "), "   \t  ");
        assert_eq!(run_pipeline("\n\n"), "\n\n");

        // Multi-line engineering specification with mixed punctuation.
        let multiline = "1. 主控：STM32F407ZET6（三点三伏）\n2. 电容：一百纳法 / 零四零二封装\n3. 地址：十六进制零叉一F零零\n4. 备注：一个人等一会儿复核，别三心二意！";
        let out = run_pipeline(multiline);
        assert!(out.contains("STM32F407ZET6（3.3V）"), "got: {out}");
        assert!(out.contains("100nF / 0402 封装"), "got: {out}");
        assert!(out.contains("十六进制 0x1F00"), "got: {out}");
        assert!(
            out.contains("一个人等一会儿复核，别三心二意！"),
            "got: {out}"
        );
        assert_eq!(out.lines().count(), 4);

        // Long text (~40 KB) stability & zero-panic check.
        let unit_chunk = "STM32F407ZET6供电三点三伏，贴一百纳法和四点七千欧零四零二封装，写入十六进制零叉一F零零，版本v四点零点零，四层板零点二毫米。";
        let long_input = unit_chunk.repeat(300);
        let long_out = run_pipeline(&long_input);
        assert!(long_out.contains("STM32F407ZET6"));
        assert!(long_out.contains("3.3V"));
        assert!(long_out.contains("100nF"));
        assert!(long_out.contains("4.7kΩ"));
        assert!(long_out.contains("0x1F00"));
        assert!(long_out.contains("v4.0.0"));
        assert!(long_out.contains("4层板"));
        assert!(long_out.contains("0.2mm"));
    }

    #[test]
    fn maintains_microsecond_scale_per_utterance_throughput() {
        let sample = "这块四层板主控用STM32F407ZET6和ESP32-P4，供电三点三伏，去耦电容一百纳法，上拉四点七千欧，零四零二封装，线宽零点二毫米，写入十六进制零叉一F零零，版本v四点零点零，支持SPI1/I2C1/RS-485/CAN-FD，一个人等一会儿复核。";
        // Warm up lazy regexes once.
        let warm = run_pipeline(sample);
        assert!(warm.contains("0x1F00"));

        let iterations = 200usize;
        let started = Instant::now();
        for _ in 0..iterations {
            let out = run_pipeline(sample);
            std::hint::black_box(out);
        }
        let avg_us = started.elapsed().as_micros() / (iterations as u128);
        // Generous debug-build ceiling (10 ms/utterance) while still catching
        // catastrophic regex backtracking regressions immediately.
        assert!(
            avg_us < 10_000,
            "average pipeline latency regressed to {avg_us} us/utterance"
        );
    }
}
