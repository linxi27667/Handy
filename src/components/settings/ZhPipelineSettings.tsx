import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";
import { ZhHotwords } from "./ZhHotwords";

interface ZhPipelineSettingsProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

export const ZhPipelineSettings: React.FC<ZhPipelineSettingsProps> =
  React.memo(({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();

    const itnEnabled = getSetting("zh_itn_enabled") ?? true;
    const spacingEnabled = getSetting("zh_spacing_enabled") ?? true;
    const rulesEnabled = getSetting("zh_rules_enabled") ?? true;

    return (
      <>
        <ToggleSwitch
          checked={itnEnabled}
          onChange={(nextEnabled) =>
            updateSetting("zh_itn_enabled", nextEnabled)
          }
          isUpdating={isUpdating("zh_itn_enabled")}
          label={t("settings.advanced.zhPipeline.itn.title")}
          description={t("settings.advanced.zhPipeline.itn.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
        />
        <ToggleSwitch
          checked={spacingEnabled}
          onChange={(nextEnabled) =>
            updateSetting("zh_spacing_enabled", nextEnabled)
          }
          isUpdating={isUpdating("zh_spacing_enabled")}
          label={t("settings.advanced.zhPipeline.spacing.title")}
          description={t("settings.advanced.zhPipeline.spacing.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
        />
        <ToggleSwitch
          checked={rulesEnabled}
          onChange={(nextEnabled) =>
            updateSetting("zh_rules_enabled", nextEnabled)
          }
          isUpdating={isUpdating("zh_rules_enabled")}
          label={t("settings.advanced.zhPipeline.rules.title")}
          description={t("settings.advanced.zhPipeline.rules.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
        />
        {rulesEnabled && (
          <ZhHotwords descriptionMode={descriptionMode} grouped={grouped} />
        )}
      </>
    );
  });
