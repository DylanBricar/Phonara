import React from "react";
import { useTranslation } from "react-i18next";
import { save, open } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { commands } from "@/bindings";
import { SettingContainer } from "../ui/SettingContainer";
import { Button } from "../ui/Button";
import { useSettings } from "@/hooks/useSettings";

interface ExportImportSettingsProps {
  grouped?: boolean;
}

export const ExportImportSettings: React.FC<ExportImportSettingsProps> = ({
  grouped = false,
}) => {
  const { t } = useTranslation();
  const { refreshSettings } = useSettings();

  const report = (error: unknown) => {
    console.error("Failed to transfer the settings:", error);
    toast.error(t("settings.about.exportImport.error"), {
      description: error instanceof Error ? error.message : String(error),
    });
  };

  const handleExport = async () => {
    try {
      const path = await save({
        defaultPath: "phonara-settings.json",
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!path) return;
      const result = await commands.exportSettings(path);
      if (result.status === "error") throw new Error(result.error);
      toast.success(t("settings.about.exportImport.exportSuccess"));
    } catch (error) {
      report(error);
    }
  };

  const handleImport = async () => {
    try {
      const path = await open({
        multiple: false,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!path) return;
      const result = await commands.importSettings(path);
      if (result.status === "error") throw new Error(result.error);
      await refreshSettings();
      toast.success(t("settings.about.exportImport.importSuccess"));
    } catch (error) {
      report(error);
    }
  };

  return (
    <SettingContainer
      title={t("settings.about.exportImport.title")}
      description={t("settings.about.exportImport.description")}
      grouped={grouped}
      layout="stacked"
    >
      <div className="flex items-center gap-2">
        <Button variant="secondary" size="md" onClick={handleExport}>
          {t("settings.about.exportImport.export")}
        </Button>
        <Button variant="secondary" size="md" onClick={handleImport}>
          {t("settings.about.exportImport.import")}
        </Button>
      </div>
    </SettingContainer>
  );
};
