# zh_pipeline — 中文增强后处理流水线

面向中文语音输入的**确定性**后处理模块（纯 Rust，不依赖任何模型），在
`src-tauri/src/zh_pipeline/`。所有阶段均为可独立开关，默认全部开启。

流水线在 `managers/transcription.rs` 的 `normalize_transcription_output` 之后单点接入，
同时覆盖**实时听写**与**后台批量/文件转写**两条路径。

## 三个阶段

| 阶段 | 文件 | 开关 | 作用 |
| :--- | :--- | :--- | :--- |
| 中文数字 ITN | `itn.rs` | `zh_itn_enabled` | 口述中文数字 → 阿拉伯数字 |
| 热词与正则纠偏 | `rules.rs` | `zh_rules_enabled` | 别名字典 + 正则替换，支持外部热词文件 |
| 中英自动空格 | `spacing.rs` | `zh_spacing_enabled` | 中英混排加空格、合并拼读字母 |

### 1. ITN（`itn.rs`）

支持整数与复合数、小数、正负号、IP/串号、日期、时间、百分比、分数、比值、
范围表达式与单位换算：

- `二十五条` → `25条`
- `十二月九号` → `12月9号`
- `三五百人` → `300~500人`，`十五六` → `15~16`，`三四个` → `3~4个`
- `五千毫安时` → `5000mAh`（配合内置单位规则）

带护栏，避免误转：成语黑名单、模糊词 `几`、动词 `点`、独立 `一` / `两`。

### 2. 热词与正则（`rules.rs`）

两种行语法（忽略空行与 `#` 注释）：

```text
规范词|误识别1|误识别2
模式 = 替换式
```

- 别名按长度降序匹配，长别名不会被短别名抢占。
- 正则替换支持 Python 风格的 `\1`..`\9` 分组引用。
- 非法正则只记 warning 并跳过，不会让转写失败。

**内置规则**：高频单位（毫安时/赫兹/伏特）与句末口述标点（逗号/句号/问号）。

**外部热词文件**（修改后自动热加载，无需重启）：

| 文件 | 位置 | 说明 |
| :--- | :--- | :--- |
| `zh_hotwords.txt` | 应用数据目录 | 别名字典 |
| `zh_rules.txt` | 应用数据目录 | 正则替换 |

> 这两个文件属于个人/私密词库，**不进公开仓库**。Windows 默认路径为
> `%APPDATA%\com.pais.handy\`。

设置里的 `zh_replacement_rules`（`string[]`）是同语法的内联规则，优先级在
内置规则之后、外部文件之前。

### 3. 中英空格（`spacing.rs`）

- 中文与英文/技术符号之间自动补空格：`这是hello世界` → `这是 hello 世界`
- 合并拼读字母：`F P 32` → `FP32`，`C O M F Y U I` → `COMFYUI`
- 保留技术符号：`C++`、`C#`、`TCP/IP`
- 纯数字不加空格：`数字123` → `数字123`，`100%的安全` → `100%的安全`
- 纯英文句子原样保留

## 语言门禁

`is_chinese_context()` 保证流水线只在中文输出时生效：

- 输出语言明确为 `ja` / `ko` → 跳过
- 输出语言为 `zh` / `yue` → 执行
- 文本含假名 → 跳过
- 否则以「是否含汉字」判定

## 设置与接入点

| 层 | 文件 |
| :--- | :--- |
| Rust 设置字段 | `src-tauri/src/settings.rs` |
| Tauri 命令 | `src-tauri/src/shortcut/mod.rs`、`src-tauri/src/lib.rs` |
| 流水线接入 | `src-tauri/src/managers/transcription.rs`、`transcription/job.rs` |
| 前端绑定 | `src/bindings.ts`、`src/stores/settingsStore.ts` |
| 设置 UI | `src/components/settings/ZhPipelineSettings.tsx`（仅在中文用户下渲染） |
| 翻译 | `src/i18n/locales/*/translation.json`（`settings.advanced.zhPipeline.*`） |

## 测试

```powershell
$env:CL = "/utf-8"
Set-Location src-tauri
cargo test --lib zh_pipeline
```
