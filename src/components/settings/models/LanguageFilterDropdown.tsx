import React, { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Globe } from "lucide-react";
import { SearchDropdown } from "@/components/ui/SearchDropdown";
import { LANGUAGES } from "@/lib/constants/languages";
import { languageName } from "@/lib/utils/languageName";

interface LanguageFilterDropdownProps {
  value: string;
  onChange: (value: string) => void;
}

export const LanguageFilterDropdown: React.FC<LanguageFilterDropdownProps> = ({
  value,
  onChange,
}) => {
  const { t, i18n } = useTranslation();
  const options = useMemo(
    () => [
      { value: "all", label: t("settings.models.filters.allLanguages") },
      ...LANGUAGES.filter((language) => language.value !== "auto").map(
        (language) => ({
          value: language.value,
          label: languageName(language.value, i18n.language),
        }),
      ),
    ],
    [t, i18n.language],
  );

  return (
    <SearchDropdown
      options={options}
      selectedValue={value}
      selectedLabel={
        options.find((option) => option.value === value)?.label ?? value
      }
      onSelect={onChange}
      label={t("settings.general.language.title")}
      searchPlaceholder={t("settings.general.language.searchPlaceholder")}
      noResults={t("settings.general.language.noResults")}
      icon={<Globe className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />}
      buttonClassName={`max-w-48 gap-1.5 rounded-lg px-3 py-1.5 text-sm font-medium ${
        value === "all"
          ? "bg-mid-gray/10 text-text/70 hover:bg-mid-gray/20"
          : "bg-logo-primary/20 text-text"
      }`}
      menuClassName="end-0 w-56"
    />
  );
};
