# Handy 中文增强版（Chinese Enhanced Edition · `feat/zh-pipeline`）

本分支基于上游 [cjpais/Handy](https://github.com/cjpais/Handy)（`v0.10.3` + 精选上游 Windows/Cargo 稳定修复），新增面向中文与中英混排工程听写场景的**确定性纯 Rust 后处理流水线（`zh_pipeline`）**、**拼音热词纠偏**、**热词设置面板**及**命令行导入/校验工具**，保持 100% 本地离线、零云端上传与 Vulkan GPU 加速。

> 上游英文原版说明见 [README.md](README.md)，模块架构细节见 [docs/zh-pipeline.md](docs/zh-pipeline.md)。

## 核心中文增强特性

### 1. 纯 Rust 确定性中文后处理流水线（`src-tauri/src/zh_pipeline/`）

在 `managers/transcription.rs` 标准化阶段单点接入，同时覆盖**实时听写**与**后台/音频文件转写**，全部阶段默认开启且可在设置页独立开关：

- **中文数字 ITN（`itn.rs`）**：将口述数字转为阿拉伯数字，覆盖整数、复合数、小数、正负号、IP/长串号（≥4 位纯数字逐位转写，防把尾段误判为区间）、日期、时间、百分比、分数、比值、范围表达式（`三五百人` → `300~500人`）与计量单位；内置成语黑名单、模糊词 `几`、动词 `点`、独立 `一/两` 与独立序数词（`第二` 保留、`第二版` → `第2版`）护栏。
- **工程单位、口述标点与规则纠偏（`rules.rs`）**：
  - 内置高频电子/计算工程单位（`吉赫兹`/`兆赫兹`/`千赫兹`/`赫兹`、`千瓦时`/`毫安时`、`千伏`/`毫伏`/`伏特`、`毫安`/`微安`，以及数字门控的 `毫秒`/`微秒`/`纳秒`/`千瓦`/`毫瓦`/`千欧`/`兆欧`/`微法`/`纳法`/`皮法`，绝不误伤普通中文 prose）。
  - 支持句首/句尾口述标点（`逗号`/`句号`/`问号`/`感叹号`/`冒号`/`分号`）及 ASR 误拼标点清理（如 `，。` → `。`、`，，` → `，`、`。。` → `。`，完整保留 `……` 与 `...`）。
  - 支持 4 种自定义规则语法，并自动去除 Windows 记事本 UTF-8 BOM（`\u{feff}`）：
    - 别名字典：`规范词|误识别1|误识别2`（按别名长度降序匹配，内置防删字校验拒绝如 `CAN|CAN总线`）
    - 正则替换：`模式 = 替换式`（支持 `\1`..`\9` 捕获组与 `\n`）
    - 正则删除：`模式 =`（替换式留空，如 `\[breath\] =`、`\\?/sil =`）
    - 拼音热词：`~正确词`（仅写规范词即可自动匹配同音/平翘舌/前后鼻音错字）
- **拼音热词引擎（`phonetic.rs`）**：仅用汉字主读音并折叠平翘舌（`zh/ch/sh` ↔ `z/c/s`）与前后鼻音（`-ng` ↔ `-n`），限定 ≥4 字纯中文词以将误伤压到最低。
- **中英混排自动空格（`spacing.rs`）**：中英文/型号之间自动补空格（`ESP32-S3`、`STM32F407`、`USB-C`、`C++`、`TCP/IP`、`HTTP/2`、`v1.3.2`、`.gitignore`、`--release`、`@tauri-apps/api`），合并拼读字母（`F P 32` → `FP32`、`I 2 C` → `I2C`），保留纯数字与纯英文句子不动。
- **语言门禁（`is_chinese_context`）**：自动跳过日语、韩语和纯英文输出，仅对中文及中英混排生效。

### 2. 热词热加载与管理体验

- **图形化设置面板**：设置页内置中文流水线开关（`ZhPipelineSettings.tsx`）与热词批量导入/校验面板（`ZhHotwords.tsx`），修改后立即生效、无需重启。
- **外部私密词库热加载**：自动按修改时间热加载 `%APPDATA%\com.pais.handy\zh_hotwords.txt` 与 `zh_rules.txt`（个人词库不入 Git）。
- **命令行热词导入与离线校验（`scripts/handy_hotwords.py`）**：

```powershell
# 离线校验词表文件（不改动现网配置，支持 --json）
python scripts/handy_hotwords.py validate .\my_hotwords.txt
python scripts/handy_hotwords.py validate .\my_hotwords.txt --json

# 单条添加 / 批量导入 / 列表 / 规则预览（支持 --file 指定目标路径）
python scripts/handy_hotwords.py add "STM32|STM三二|思替M三二"
python scripts/handy_hotwords.py add "~微控制器"
python scripts/handy_hotwords.py import .\my_hotwords.txt
python scripts/handy_hotwords.py check "这块为控制器用STM三二"
python scripts/handy_hotwords.py list
```

### 3. 上游关键修复同步（安全挑选，未触碰 CI workflow）

基于 `v0.10.3`（`bd77b22e`），已同步上游关键修复：
- Windows `TaskbarCreated` 登录/资源管理器重启导致托盘与快捷键线程死锁修复（`tao` patch）
- `tauri-build` 升级至 `2.7` 以兼容 Cargo `1.100+` 构建输出目录布局
- 模型列表连字符目录 ID 匹配与表头列宽防溢出修复

---

## Windows MSVC 构建与测试指南

> **重要提示（Windows MSVC）**：在简体中文 Windows（代码页 GBK/936）下编译依赖 C/C++ 原生库（`transcribe-cpp` / `ggml` / `libopus`）时，**必须设置 `CL=/utf-8`**，否则 MSVC 可能因源码中的 UTF-8 字符报错。

### 环境前置

- Rust toolchain（推荐 1.89+；已兼容 Cargo 1.100+）
- Visual Studio Build Tools（MSVC C++ 工具集）+ CMake
- Vulkan SDK（用于 Windows x86_64 GPU 加速）
- Bun（前端依赖与构建）

### 运行测试

```powershell
# 1. 运行中文后处理流水线 Rust 单元测试（Windows 务必设置 CL=/utf-8）
$env:CL = "/utf-8"
Set-Location src-tauri
cargo test --lib zh_pipeline

# 2. 运行全量 Rust lib 单元测试
cargo test --lib

# 3. 运行热词导入/校验 CLI 的 Python 单元测试
Set-Location ..
python -m unittest discover -s scripts -p "test_*.py" -v
```

### 构建 Release 二进制

```powershell
$env:CL = "/utf-8"
bun install
bun run build
Set-Location src-tauri
cargo build --release
# 生成可执行文件：src-tauri\target\release\handy.exe
```

---

## 许可与声明

本仓库遵循上游 MIT 协议（见 [LICENSE](LICENSE)）。本分支为社区中文增强维护版本，非上游官方发行版；Handy 名称、图标及品牌资产归原作者所有。
