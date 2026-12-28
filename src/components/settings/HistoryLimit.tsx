import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ask } from "@tauri-apps/plugin-dialog";
import { useSettingsStore } from "../../stores/settingsStore";
import { useSettings } from "../../hooks/useSettings";
import { Input } from "../ui/Input";
import { SettingContainer } from "../ui/SettingContainer";

const DEFAULT_LIMIT = 5;
const MAX_LIMIT = 1000;

interface HistoryLimitProps {
  descriptionMode?: "tooltip" | "inline";
  grouped?: boolean;
}

export const HistoryLimit: React.FC<HistoryLimitProps> = ({
  descriptionMode = "inline",
  grouped = false,
}) => {
  const { t } = useTranslation();
  const { getSetting, updateSetting, isUpdating } = useSettings();

  const historyLimit = getSetting("history_limit") ?? DEFAULT_LIMIT;
  const [draft, setDraft] = useState(String(historyLimit));

  useEffect(() => setDraft(String(historyLimit)), [historyLimit]);

  // Saved on blur or Enter: while typing "100", saving "1" would delete
  // almost the whole history.
  const save = async () => {
    const value = Number.parseInt(draft, 10);
    const limit = Math.min(Math.max(value, 0), MAX_LIMIT);
    if (Number.isNaN(value) || limit === historyLimit) {
      setDraft(String(historyLimit));
      return;
    }
    const confirmed =
      limit > historyLimit ||
      getSetting("recording_retention_period") !== "preserve_limit" ||
      (await ask(t("settings.debug.historyLimit.lowerConfirm"), {
        title: t("settings.debug.historyLimit.title"),
        kind: "warning",
      }));
    if (confirmed) await updateSetting("history_limit", limit);
    // The store holds the previous limit again when the save was refused.
    const saved = useSettingsStore.getState().settings?.history_limit;
    setDraft(String(saved ?? historyLimit));
  };

  return (
    <SettingContainer
      title={t("settings.debug.historyLimit.title")}
      description={t("settings.debug.historyLimit.description")}
      descriptionMode={descriptionMode}
      grouped={grouped}
      layout="horizontal"
    >
      <div className="flex items-center space-x-2">
        <Input
          type="number"
          min="0"
          max={MAX_LIMIT}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onBlur={() => void save()}
          onKeyDown={(event) => {
            if (event.key === "Enter") event.currentTarget.blur();
          }}
          disabled={isUpdating("history_limit")}
          className="w-20"
        />
        <span className="text-sm text-text">
          {t("settings.debug.historyLimit.entries")}
        </span>
      </div>
    </SettingContainer>
  );
};
