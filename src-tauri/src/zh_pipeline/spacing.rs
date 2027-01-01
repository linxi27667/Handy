//! CJK–ASCII auto-spacing and spelled-letter merging.

use once_cell::sync::Lazy;
use regex::Regex;

static ASCII_RUN_PATTERN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)[ ]*(?:(?:--|\.|@)[a-z][a-z0-9 \t'.,!+#/_:@%&?\-ΩΩµμ℃°]*[a-z0-9+#%ΩΩµμ℃°]|(?:--|\.|@)[a-z]|(?:\+|-|±)\d[a-z0-9 \t'.,!+#/_:@%&?\-ΩΩµμ℃°]*[a-z0-9+#%ΩΩµμ℃°]|(?:\+|-|±)\d|[a-z0-9+#][a-z0-9 \t'.,!+#/_:@%&?\-ΩΩµμ℃°]*[a-z0-9+#%ΩΩµμ℃°]|[a-z0-9])[ ]*",
    )
    .unwrap()
});

fn is_unit_symbol(c: char) -> bool {
    matches!(c, 'Ω' | 'Ω' | 'µ' | 'μ' | '℃')
}

fn is_han(c: char) -> bool {
    matches!(
        c,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{3134F}'
    )
}

/// Adjusts spacing between Chinese characters and English words/technical terms,
/// and merges spelled-out letter/digit sequences such as `"F P 32"` -> `"FP32"`.
/// Pure numbers (e.g. `"123"`, `"100%"`) do not get extra spaces inserted.
pub fn adjust_space(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(text.len() + 8);
    let mut last = 0;

    for m in ASCII_RUN_PATTERN.find_iter(text) {
        out.push_str(&text[last..m.start()]);

        let raw = m.as_str();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            out.push_str(raw);
            last = m.end();
            continue;
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        let merged = if parts.len() > 1
            && parts
                .iter()
                .any(|p| p.chars().any(|c| c.is_ascii_alphabetic()))
            && parts
                .iter()
                .all(|p| p.chars().count() == 1 || p.chars().all(|c| c.is_ascii_digit()))
        {
            parts.concat()
        } else {
            trimmed.to_string()
        };

        let has_alpha = merged
            .chars()
            .any(|c| c.is_ascii_alphabetic() || is_unit_symbol(c));
        let left_is_han = text[..m.start()].chars().next_back().is_some_and(is_han);
        let right_is_han = text[m.end()..].chars().next().is_some_and(is_han);

        if left_is_han {
            if has_alpha {
                out.push(' ');
            }
        } else if raw.starts_with(' ') {
            out.push(' ');
        }

        out.push_str(&merged);

        if right_is_han {
            if has_alpha {
                out.push(' ');
            }
        } else if raw.ends_with(' ') && !left_is_han {
            out.push(' ');
        }

        last = m.end();
    }

    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_spaces_around_english_words() {
        assert_eq!(adjust_space("这是hello世界"), "这是 hello 世界");
        assert_eq!(adjust_space("hello世界"), "hello 世界");
        assert_eq!(adjust_space("这是hello"), "这是 hello");
        assert_eq!(adjust_space("这是   hello   "), "这是 hello");
        assert_eq!(
            adjust_space("这是一个iPhone15手机"),
            "这是一个 iPhone15 手机"
        );
        assert_eq!(
            adjust_space("Mixed中文English测试"),
            "Mixed 中文 English 测试"
        );
        assert_eq!(
            adjust_space("用 AI 把K3Cloud 资料"),
            "用 AI 把 K3Cloud 资料"
        );
    }

    #[test]
    fn merges_spelled_letters_and_preserves_tech_symbols() {
        assert_eq!(
            adjust_space("尝试一下 C O M F Y U I 怎么样"),
            "尝试一下 COMFYUI 怎么样"
        );
        assert_eq!(
            adjust_space("你可以试一下 F P 32 和 F P 16 如何"),
            "你可以试一下 FP32 和 FP16 如何"
        );
        assert_eq!(adjust_space("C++是非常强的语言"), "C++ 是非常强的语言");
        assert_eq!(adjust_space("TCP/IP协议"), "TCP/IP 协议");
        assert_eq!(adjust_space("C#也是一门语言"), "C# 也是一门语言");
    }

    #[test]
    fn leaves_pure_numbers_and_english_sentences_untouched() {
        assert_eq!(adjust_space("数字123也会测试"), "数字123也会测试");
        assert_eq!(adjust_space("100%的安全"), "100%的安全");
        assert_eq!(adjust_space("I have a phone"), "I have a phone");
    }

    #[test]
    fn handles_mixed_tech_terms_flags_dotfiles_and_scoped_packages() {
        assert_eq!(
            adjust_space("用ESP32-S3和STM32F407调试USB-C与Wi-Fi6接口"),
            "用 ESP32-S3 和 STM32F407 调试 USB-C 与 Wi-Fi6 接口"
        );
        assert_eq!(
            adjust_space("查看.gitignore文件和.env配置"),
            "查看 .gitignore 文件和 .env 配置"
        );
        assert_eq!(
            adjust_space("执行cargo build --release编译Tauri应用"),
            "执行 cargo build --release 编译 Tauri 应用"
        );
        assert_eq!(
            adjust_space("添加--release参数后发布v1.3.2版本"),
            "添加 --release 参数后发布 v1.3.2 版本"
        );
        assert_eq!(
            adjust_space("安装@tauri-apps/api依赖并启用HTTP/2与gRPC"),
            "安装 @tauri-apps/api 依赖并启用 HTTP/2 与 gRPC"
        );
        assert_eq!(
            adjust_space("配置 I 2 C 总线与 U A R T 串口和 R T O S 任务"),
            "配置 I2C 总线与 UART 串口和 RTOS 任务"
        );
        assert_eq!(
            adjust_space("访问https://example.com/docs?lang=zh查看文档"),
            "访问 https://example.com/docs?lang=zh 查看文档"
        );
        assert_eq!(
            adjust_space("Wait. Next sentence stays intact."),
            "Wait. Next sentence stays intact."
        );
    }

    #[test]
    fn preserves_engineering_tokens_unicode_units_and_signed_values() {
        assert_eq!(
            adjust_space("电阻4.7kΩ和50Ω阻抗匹配"),
            "电阻 4.7kΩ 和 50Ω 阻抗匹配"
        );
        assert_eq!(
            adjust_space("电容100nF和10μF贴0402封装"),
            "电容 100nF 和 10μF 贴0402封装"
        );
        assert_eq!(
            adjust_space("温度-40℃到+85℃，精度±1%以内"),
            "温度 -40℃ 到 +85℃，精度±1%以内"
        );
        assert_eq!(
            adjust_space("烧录STM32F407ZET6和ESP32-P4的v4.0.0到0x1F00地址"),
            "烧录 STM32F407ZET6 和 ESP32-P4 的 v4.0.0 到 0x1F00 地址"
        );
        assert_eq!(
            adjust_space("支持SPI1/I2C1/RS-485/CAN-FD与PA9和GPIO_12引脚"),
            "支持 SPI1/I2C1/RS-485/CAN-FD 与 PA9 和 GPIO_12 引脚"
        );
        assert_eq!(
            adjust_space("配置 P A 9 和 G P I O 12 与 S P I 1"),
            "配置 PA9 和 GPIO12 与 SPI1"
        );
        // Consecutive pure numbers must never be glued together.
        assert_eq!(adjust_space("编号11 12测试"), "编号11 12测试");
    }
}
