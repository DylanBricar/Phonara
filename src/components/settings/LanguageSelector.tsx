import React, { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { SettingContainer } from "../ui/SettingContainer";
import { ResetButton } from "../ui/ResetButton";
import { SearchDropdown } from "../ui/SearchDropdown";
import { useSettings } from "../../hooks/useSettings";
import { languageName } from "../../lib/utils/languageName";
import {
  recognitionLanguage,
  SELECTABLE_LANGUAGES,
  supportsLanguageCode,
} from "../../lib/constants/languages";

interface LanguageSelectorProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
  supportedLanguages?: string[];
  // Whether the model can auto-detect language. Gates the "Auto" option:
  // must-pick models (no detection) omit it and force a concrete choice.
  supportsLanguageDetection?: boolean;
}

// Convert a concrete or aliased code to the picker entry that represents it.
// Chinese script intents are already selectable and must remain intact; model
// codes such as `en-US` and `nb` resolve to their canonical `en` / `no` entry.
const pickerLanguage = (languageCode: string): string =>
  SELECTABLE_LANGUAGES.some((language) => language.value === languageCode)
    ? languageCode
    : recognitionLanguage(languageCode);

// Mirrors the matching logic of `effective_language` in
// src-tauri/src/managers/model.rs. The Rust function is authoritative for the
// *concrete* code the engine receives (e.g. `nb`); this resolves the canonical
// picker intent (e.g. `no`) so model switches preserve the user's language.
const effectiveLanguage = (
  intent: string,
  supported: string[],
  supportsDetection: boolean,
): string => {
  if (supported.length === 0) return pickerLanguage(intent);
  if (intent !== "auto" && supportsLanguageCode(supported, intent))
    return pickerLanguage(intent);
  if (supportsDetection) return "auto";
  if (supportsLanguageCode(supported, "en")) return "en";
  return pickerLanguage(supported[0]);
};

export const LanguageSelector: React.FC<LanguageSelectorProps> = ({
  descriptionMode = "tooltip",
  grouped = false,
  supportedLanguages,
  supportsLanguageDetection = true,
}) => {
  const { t, i18n } = useTranslation();
  const { getSetting, updateSetting, resetSetting, isUpdating } = useSettings();

  // The persisted *intent* (auto | code). What's actually used/shown is the
  // effective value resolved against the current model's capabilities.
  const intent = getSetting("selected_language") || "auto";
  const selectedLanguage = effectiveLanguage(
    intent,
    supportedLanguages ?? [],
    supportsLanguageDetection,
  );

  const availableLanguages = useMemo(() => {
    if (!supportedLanguages || supportedLanguages.length === 0)
      return SELECTABLE_LANGUAGES;
    return SELECTABLE_LANGUAGES.filter((lang) =>
      lang.value === "auto"
        ? supportsLanguageDetection
        : supportsLanguageCode(supportedLanguages, lang.value),
    );
  }, [supportedLanguages, supportsLanguageDetection]);

  const nameOf = (code: string) =>
    code === "auto"
      ? t("settings.general.language.auto")
      : languageName(code, i18n.language);

  const handleReset = async () => {
    await resetSetting("selected_language");
  };

  return (
    <SettingContainer
      title={t("settings.general.language.title")}
      description={t("settings.general.language.description")}
      descriptionMode={descriptionMode}
      grouped={grouped}
    >
      <div className="flex items-center space-x-1">
        <SearchDropdown
          options={availableLanguages.map(({ value }) => ({
            value,
            label: nameOf(value),
          }))}
          selectedValue={selectedLanguage}
          selectedLabel={nameOf(selectedLanguage)}
          onSelect={(value) => void updateSetting("selected_language", value)}
          searchPlaceholder={t("settings.general.language.searchPlaceholder")}
          noResults={t("settings.general.language.noResults")}
          disabled={isUpdating("selected_language")}
          buttonClassName="min-w-[200px] cursor-pointer justify-between gap-2 rounded-md border border-mid-gray/80 bg-mid-gray/10 px-2 py-1 text-start text-sm font-semibold hover:border-logo-primary hover:bg-logo-primary/10"
        />
        <ResetButton
          onClick={handleReset}
          disabled={isUpdating("selected_language")}
        />
      </div>
    </SettingContainer>
  );
};
