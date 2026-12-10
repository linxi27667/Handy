import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { notify } from "@/stores/noticeStore";
import { useSettings } from "../../hooks/useSettings";
import { isComposingKeyEvent } from "../../lib/utils/keyboard";
import { Input } from "../ui/Input";
import { Textarea } from "../ui/Textarea";
import { Button } from "../ui/Button";
import { SettingContainer } from "../ui/SettingContainer";

interface ZhHotwordsProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

const MAX_RULES = 500;
const MAX_LINE_LEN = 200;

/**
 * Shortest word the backend will match phonetically. Shorter words collide
 * with ordinary text too often (measured: 9.7 false hits per 2-character word).
 */
const MIN_PHONETIC_CHARS = 4;

const isHan = (c: string) => {
  const code = c.codePointAt(0) ?? 0;
  return (
    (code >= 0x3400 && code <= 0x4dbf) || (code >= 0x4e00 && code <= 0x9fff)
  );
};

/** Keeps a rule line safe to store and free of stray quotes/newlines. */
const normalizeRule = (line: string) =>
  line
    .replace(/["'<>]/g, "")
    .replace(/\s+/g, " ")
    .trim();

/**
 * A rule is usable when it is an alias line (`词|别名`), a regex (`模式 = 替换`,
 * or a deletion rule ending at `=`), or a phonetic hotword (`~词`).
 */
const isValidRule = (line: string) => {
  if (!line || line.length > MAX_LINE_LEN) return false;
  if (line.startsWith("#")) return true;

  if (line.startsWith("~")) {
    const word = line.slice(1).trim();
    const chars = Array.from(word);
    return (
      chars.length >= MIN_PHONETIC_CHARS && chars.every((c) => isHan(c))
    );
  }

  if (line.includes(" = ")) return true;
  if (line.endsWith("=") && line.slice(0, -1).trim().length > 0) return true;

  const parts = line.split("|").map((p) => p.trim());
  if (parts.length < 2 || !parts.every((p) => p.length > 0)) return false;
  // An alias that merely contains the canonical word is a real word, not a
  // misrecognition: replacing it would delete characters (CAN总线 -> CAN).
  const target = parts[0];
  return !parts.slice(1).some((a) => a !== target && a.includes(target));
};

export const ZhHotwords: React.FC<ZhHotwordsProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();
    const [newRule, setNewRule] = useState("");
    const [bulkOpen, setBulkOpen] = useState(false);
    const [bulkText, setBulkText] = useState("");

    const rules: string[] = getSetting("zh_replacement_rules") ?? [];
    const busy = isUpdating("zh_replacement_rules");
    const normalized = normalizeRule(newRule);

    const handleAdd = () => {
      if (!isValidRule(normalized)) {
        notify({ title: t("settings.advanced.zhHotwords.invalid") });
        return;
      }
      if (rules.includes(normalized)) {
        notify({
          title: t("settings.advanced.zhHotwords.duplicate", {
            rule: normalized,
          }),
        });
        return;
      }
      if (rules.length >= MAX_RULES) {
        notify({ title: t("settings.advanced.zhHotwords.tooMany") });
        return;
      }
      updateSetting("zh_replacement_rules", [...rules, normalized]);
      setNewRule("");
    };

    const handleRemove = (rule: string) => {
      updateSetting(
        "zh_replacement_rules",
        rules.filter((r) => r !== rule),
      );
    };

    const handleBulkImport = () => {
      const incoming = bulkText
        .split("\n")
        .map(normalizeRule)
        .filter((l) => l.length > 0);

      const valid = incoming.filter(isValidRule);
      if (valid.length === 0) {
        notify({ title: t("settings.advanced.zhHotwords.invalid") });
        return;
      }

      const merged = [...rules];
      let added = 0;
      let skipped = 0;
      for (const rule of valid) {
        if (merged.includes(rule) || merged.length >= MAX_RULES) {
          skipped += 1;
          continue;
        }
        merged.push(rule);
        added += 1;
      }

      updateSetting("zh_replacement_rules", merged);
      setBulkText("");
      setBulkOpen(false);
      notify({
        title: t("settings.advanced.zhHotwords.imported", {
          added,
          skipped,
        }),
      });
    };

    const handleKeyDown = (e: React.KeyboardEvent) => {
      if (isComposingKeyEvent(e.nativeEvent)) return;
      if (e.key === "Enter") {
        e.preventDefault();
        handleAdd();
      }
    };

    return (
      <>
        <SettingContainer
          title={t("settings.advanced.zhHotwords.title")}
          description={t("settings.advanced.zhHotwords.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
        >
          <div className="flex items-center gap-2">
            <Input
              type="text"
              className="max-w-64"
              value={newRule}
              onChange={(e) => setNewRule(e.target.value)}
              onKeyDown={handleKeyDown}
              placeholder={t("settings.advanced.zhHotwords.placeholder")}
              variant="compact"
              disabled={busy}
            />
            <Button
              onClick={handleAdd}
              disabled={!normalized || busy}
              variant="primary"
              size="md"
            >
              {t("settings.advanced.zhHotwords.add")}
            </Button>
            <Button
              onClick={() => setBulkOpen((v) => !v)}
              disabled={busy}
              variant="secondary"
              size="md"
            >
              {t("settings.advanced.zhHotwords.bulk")}
            </Button>
          </div>
        </SettingContainer>

        {bulkOpen && (
          <div
            className={`px-4 p-2 flex flex-col gap-2 ${grouped ? "" : "rounded-lg border border-line"}`}
          >
            <Textarea
              value={bulkText}
              onChange={(e) => setBulkText(e.target.value)}
              placeholder={t("settings.advanced.zhHotwords.bulkPlaceholder")}
              variant="compact"
              disabled={busy}
              rows={6}
            />
            <div className="flex items-center gap-2">
              <Button
                onClick={handleBulkImport}
                disabled={!bulkText.trim() || busy}
                variant="primary"
                size="sm"
              >
                {t("settings.advanced.zhHotwords.bulkImport")}
              </Button>
              <Button
                onClick={() => setBulkOpen(false)}
                variant="secondary"
                size="sm"
              >
                {t("settings.advanced.zhHotwords.bulkCancel")}
              </Button>
            </div>
          </div>
        )}

        {rules.length > 0 && (
          <div
            className={`px-4 p-2 ${grouped ? "" : "rounded-lg border border-line"} flex flex-wrap gap-1`}
          >
            {rules.map((rule) => (
              <Button
                key={rule}
                onClick={() => handleRemove(rule)}
                disabled={busy}
                variant="secondary"
                size="sm"
                className="inline-flex items-center gap-1 cursor-pointer"
                aria-label={t("settings.advanced.zhHotwords.remove", { rule })}
              >
                <span>{rule}</span>
                <svg
                  className="w-3 h-3"
                  fill="none"
                  stroke="currentColor"
                  viewBox="0 0 24 24"
                >
                  <path
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    strokeWidth={2}
                    d="M6 18L18 6M6 6l12 18"
                  />
                </svg>
              </Button>
            ))}
          </div>
        )}
      </>
    );
  },
);
