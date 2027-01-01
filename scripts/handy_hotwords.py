#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
Handy 中文热词导入与校验工具

用法：
  python handy_hotwords.py [--file PATH] add      "STM32|STM三二|思替M三二"
  python handy_hotwords.py [--file PATH] add      "毫安时 = mAh"
  python handy_hotwords.py [--file PATH] import   词表.txt
  python handy_hotwords.py [--file PATH] import   -            # 从 stdin 读
  python handy_hotwords.py [--file PATH] validate [词表.txt|-] [--json]
  python handy_hotwords.py [--file PATH] list
  python handy_hotwords.py [--file PATH] check    "这块为控制器用STM三二"
  python handy_hotwords.py [--file PATH] path

默认写入 %APPDATA%\\com.pais.handy\\zh_hotwords.txt（亦可通过 --file 或
HANDY_HOTWORDS_FILE 指定自定义文件路径），Handy 按修改时间热加载，无需重启。
规则先做语法、长度、拼音热词与防删字误伤校验，重复项自动跳过。
"""
import json
import os
import re
import sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

APP_DIR = os.path.join(os.environ.get("APPDATA", ""), "com.pais.handy")
DEFAULT_HOTWORDS = os.path.join(APP_DIR, "zh_hotwords.txt")
HOTWORDS = os.environ.get("HANDY_HOTWORDS_FILE") or DEFAULT_HOTWORDS
MAX_RULES = 2000
MAX_LINE = 200

HEADER = """# zh_hotwords.txt — 个人热词与别名纠偏
# 语法：规范词|误识别1|误识别2   （别名按长度优先匹配）
#       模式 = 替换式           （正则，支持 \\1..\\9 分组）
#       模式 =                  （正则删除，替换式留空）
#       ~正确词                 （拼音热词，只写正确词）
# 修改后自动热加载，无需重启 Handy。文件不进公开仓库。
#
# 写别名的一条铁律：别名必须是「目标词的误识别」，
# 不能是包含目标词的更长正常词（否则会删字，例如 CAN总线 → CAN）。
#
# 拼音热词：只写正确词，系统按读音自动找错字（平翘舌、前后鼻音都算）。
# 仅支持 4 字及以上的纯中文词——实测短词同音误伤太多（2 字词平均 9.7 处）。
"""


def is_han(c):
    return "\u3400" <= c <= "\u4dbf" or "\u4e00" <= c <= "\u9fff"


MIN_PHONETIC_CHARS = 4


def normalize(line):
    line = line.lstrip("\ufeff")
    line = line.replace('"', "").replace("'", "").replace("<", "").replace(">", "")
    return re.sub(r"\s+", " ", line).strip()


def classify(line):
    """Returns ('comment'|'alias'|'regex'|'phonetic'|'empty'|'invalid', detail)."""
    if not line:
        return "empty", ""
    if line.startswith("#"):
        return "comment", ""
    if len(line) > MAX_LINE:
        return "invalid", "too long"
    if line.startswith("~"):
        word = line[1:].strip()
        if not word:
            return "invalid", "phonetic needs a word after ~"
        if not all(is_han(c) for c in word):
            return "invalid", "phonetic word must be all Chinese"
        if len(word) < MIN_PHONETIC_CHARS:
            return (
                "invalid",
                f"phonetic word needs {MIN_PHONETIC_CHARS}+ characters "
                f"(short words collide with ordinary text)",
            )
        return "phonetic", word
    if " = " in line:
        pat, _, rep = line.partition(" = ")
        pat, rep = pat.strip(), rep.strip()
        if not pat:
            return "invalid", "empty pattern"
        try:
            re.compile(pat)
        except re.error as e:
            return "invalid", f"bad regex: {e}"
        return "regex", rep
    if line.endswith("="):
        # A deletion rule may end at the `=`: without this it has neither
        # " = " nor "|", and the whole line would be silently dropped.
        pat = line[:-1].strip()
        if not pat:
            return "invalid", "empty pattern"
        try:
            re.compile(pat)
        except re.error as e:
            return "invalid", f"bad regex: {e}"
        return "regex", ""
    if "|" in line:
        parts = [p.strip() for p in line.split("|")]
        if len(parts) < 2 or not all(parts):
            return "invalid", "alias needs canonical|alias"
        target, aliases = parts[0], parts[1:]
        if target in aliases:
            return "invalid", "alias equals canonical"
        # An alias that merely contains the canonical word is a real word, not a
        # misrecognition: replacing it would delete characters (CAN总线 -> CAN).
        risky = [a for a in aliases if target in a and a != target]
        if risky:
            return "invalid", f"alias contains canonical, would delete text: {risky}"
        return "alias", target
    return "invalid", "needs |, ' = ' or ~"


def read_lines(target_path=None):
    path = target_path or HOTWORDS
    if not os.path.isfile(path):
        return []
    with open(path, encoding="utf-8-sig") as f:
        return [l.rstrip("\r\n") for l in f]


def existing_keys(target_path=None):
    keys = set()
    for l in read_lines(target_path):
        n = normalize(l)
        kind, _ = classify(n)
        if kind in ("alias", "regex", "phonetic"):
            keys.add(n)
    return keys


def validate_lines(lines):
    """Validates rule lines without mutating any file and returns a summary dict."""
    counts = {"alias": 0, "regex": 0, "phonetic": 0}
    seen = set()
    duplicates = []
    errors = []

    for idx, raw in enumerate(lines, start=1):
        n = normalize(raw)
        kind, detail = classify(n)
        if kind in ("empty", "comment"):
            continue
        if kind == "invalid":
            errors.append({"line": idx, "raw": raw.strip(), "reason": detail})
            continue
        if n in seen:
            duplicates.append({"line": idx, "rule": n})
            continue
        seen.add(n)
        counts[kind] += 1

    valid_total = sum(counts.values())
    if valid_total > MAX_RULES:
        errors.append(
            {
                "line": 0,
                "raw": "",
                "reason": f"rule count {valid_total} exceeds limit {MAX_RULES}",
            }
        )

    return {
        "ok": len(errors) == 0,
        "valid_total": valid_total,
        "counts": counts,
        "duplicates": duplicates,
        "errors": errors,
    }


def append_rules(new_lines, target_path=None):
    path = target_path or HOTWORDS
    parent = os.path.dirname(os.path.abspath(path))
    if parent:
        os.makedirs(parent, exist_ok=True)
    keys = existing_keys(path)
    added, skipped, invalid = [], [], []

    for raw in new_lines:
        n = normalize(raw)
        kind, detail = classify(n)
        if kind in ("empty", "comment"):
            continue
        if kind == "invalid":
            invalid.append((raw, detail))
            continue
        if n in keys:
            skipped.append(n)
            continue
        keys.add(n)
        added.append(n)

    total = len(keys)
    if total > MAX_RULES:
        print(f"! 规则总数将超过 {MAX_RULES}，已中止写入")
        return 1

    if added:
        exists = os.path.isfile(path)
        with open(path, "a", encoding="utf-8") as f:
            if not exists:
                f.write(HEADER)
            f.write("\n# ---- 导入 %d 条 ----\n" % len(added))
            for r in added:
                f.write(r + "\n")

    for r in added:
        print(f"+ {r}")
    for r in skipped:
        print(f"= 跳过重复 {r}")
    for raw, why in invalid:
        print(f"! 无效 {raw!r} ({why})")
    print(f"\n新增 {len(added)} 条，跳过 {len(skipped)} 条，无效 {len(invalid)} 条")
    print(f"文件：{path}")
    return 0 if not invalid else 1


def fold_syllable(syl):
    """Folds a toneless pinyin syllable the way phonetic.rs does."""
    s = syl.lower()
    for src, dst in (("zh", "z"), ("ch", "c"), ("sh", "s")):
        if s.startswith(src):
            s = dst + s[len(src) :]
            break
    if s.endswith("ng"):
        s = s[:-2] + "n"
    return s


def primary_key(c):
    """Folded primary reading of one character, or None when it has none."""
    from pypinyin import lazy_pinyin

    py = lazy_pinyin(c)
    if not py or not py[0]:
        return None
    return fold_syllable(py[0])


def apply_phonetic(text, words):
    """Mimics phonetic.rs: rewrite same-length all-Han windows that read alike."""
    if not words or not text:
        return text
    chars = list(text)
    # Longest first, so a longer canonical word is never shadowed.
    ordered = sorted(words, key=lambda w: -len(w))
    out = []
    i = 0
    while i < len(chars):
        hit = None
        for w in ordered:
            n = len(w)
            if i + n > len(chars):
                continue
            window = chars[i : i + n]
            if not all(is_han(c) for c in window) or "".join(window) == w:
                continue
            keys = [primary_key(c) for c in window]
            targets = [primary_key(c) for c in w]
            if all(
                k is not None and t is not None and k == t
                for k, t in zip(keys, targets)
            ):
                hit = w
                break
        if hit:
            out.append(hit)
            i += len(hit)
        else:
            out.append(chars[i])
            i += 1
    return "".join(out)


def apply_text(text, rules_lines):
    """Mimics rules.rs + spacing.rs closely enough to preview behaviour."""
    aliases, regexes, phonetic = [], [], []
    for l in rules_lines:
        n = normalize(l)
        kind, detail = classify(n)
        if kind == "alias":
            target = detail
            for a in [p.strip() for p in n.split("|")][1:]:
                if a and a != target:
                    aliases.append((a, target))
        elif kind == "regex":
            if " = " in n:
                pat, _, rep = n.partition(" = ")
            else:
                pat, rep = n[:-1], ""
            regexes.append((re.compile(pat.strip()), rep.strip()))
        elif kind == "phonetic":
            phonetic.append(detail)

    aliases.sort(key=lambda x: -len(x[0]))

    out = text
    for a, t in aliases:
        out = out.replace(a, t)
    out = apply_phonetic(out, phonetic)
    for rx, rep in regexes:
        rep = re.sub(r"\\(\d)", r"\\\1", rep)
        out = rx.sub(rep, out)
    return out


def main(argv=None):
    args = list(sys.argv[1:] if argv is None else argv)
    target_path = HOTWORDS
    as_json = False

    cleaned = []
    i = 0
    while i < len(args):
        if args[i] == "--file":
            if i + 1 >= len(args):
                print("用法错误: --file 需要指定路径")
                return 1
            target_path = args[i + 1]
            i += 2
        elif args[i].startswith("--file="):
            target_path = args[i].split("=", 1)[1]
            i += 1
        elif args[i] == "--json":
            as_json = True
            i += 1
        else:
            cleaned.append(args[i])
            i += 1

    if not cleaned or cleaned[0] in ("-h", "--help"):
        print(__doc__)
        return 0

    cmd = cleaned[0]
    rest = cleaned[1:]

    if cmd == "path":
        print(target_path)
        return 0

    if cmd == "list":
        lines = read_lines(target_path)
        n = 0
        for l in lines:
            kind, _ = classify(normalize(l))
            if kind in ("alias", "regex", "phonetic"):
                n += 1
                print(f"  [{kind:8}] {l.strip()}")
        print(f"\n共 {n} 条规则")
        return 0

    if cmd == "add":
        if not rest:
            print("用法: add '规范词|别名' 或 '模式 = 替换' 或 '~正确词'")
            return 1
        return append_rules([" ".join(rest)], target_path=target_path)

    if cmd == "import":
        if not rest or rest[0] == "-":
            data = sys.stdin.read()
        else:
            src = rest[0]
            if not os.path.isfile(src):
                print(f"找不到文件: {src}")
                return 1
            with open(src, encoding="utf-8-sig") as f:
                data = f.read()
        return append_rules(data.splitlines(), target_path=target_path)

    if cmd == "validate":
        if not rest:
            if not os.path.isfile(target_path):
                print(f"找不到文件: {target_path}")
                return 1
            lines = read_lines(target_path)
            source_label = target_path
        elif rest[0] == "-":
            lines = sys.stdin.read().splitlines()
            source_label = "<stdin>"
        else:
            src = rest[0]
            if not os.path.isfile(src):
                print(f"找不到文件: {src}")
                return 1
            lines = read_lines(src)
            source_label = src

        report = validate_lines(lines)
        if as_json:
            print(json.dumps({"source": source_label, **report}, ensure_ascii=False, indent=2))
        else:
            c = report["counts"]
            print(
                f"校验完成 ({source_label}): 有效 {report['valid_total']} 条 "
                f"(alias={c['alias']}, regex={c['regex']}, phonetic={c['phonetic']}), "
                f"重复 {len(report['duplicates'])} 条, 错误 {len(report['errors'])} 条"
            )
            for dup in report["duplicates"]:
                print(f"  = 第 {dup['line']} 行重复: {dup['rule']}")
            for err in report["errors"]:
                print(f"  ! 第 {err['line']} 行无效: {err['raw']!r} ({err['reason']})")
        return 0 if report["ok"] else 1

    if cmd == "check":
        if not rest:
            print("用法: check '要测试的句子'")
            return 1
        text = " ".join(rest)
        print(f"IN : {text}")
        print(f"OUT: {apply_text(text, read_lines(target_path))}")
        return 0

    print(f"未知命令: {cmd}")
    print(__doc__)
    return 1


if __name__ == "__main__":
    sys.exit(main())
