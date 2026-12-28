import React, { useCallback, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { RefreshCcw, Search, X } from "lucide-react";
import { ask } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import type { ModelCardStatus } from "@/components/onboarding";
import { ModelCard } from "@/components/onboarding";
import { useModelStore } from "@/stores/modelStore";
import type { ModelInfo } from "@/bindings";
import {
  getTranslatedModelName,
  getTranslatedModelDescription,
} from "@/lib/utils/modelTranslation";
import { supportsLanguageCode } from "@/lib/constants/languages";
import { ProcessingModelsSection } from "./ProcessingModelsSection";
import { LanguageFilterDropdown } from "./LanguageFilterDropdown";

const modelSupportsLanguage = (model: ModelInfo, langCode: string): boolean => {
  return supportsLanguageCode(model.supported_languages, langCode);
};

const isLegacyModel = (model: ModelInfo): boolean =>
  typeof model.source === "object" && "Url" in model.source;

type ModelsTab = "transcription" | "processing";

export const ModelsSettings: React.FC = () => {
  const { t } = useTranslation();
  const [activeTab, setActiveTab] = useState<ModelsTab>("transcription");
  const [switchingModelId, setSwitchingModelId] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [languageFilter, setLanguageFilter] = useState("all");
  const [modelSearchQuery, setModelSearchQuery] = useState("");
  const searchInputRef = useRef<HTMLInputElement>(null);
  const {
    models,
    currentModel,
    downloadingModels,
    downloadProgress,
    downloadStats,
    verifyingModels,
    extractingModels,
    loading,
    isRescanning,
    downloadModel,
    cancelDownload,
    selectModel,
    deleteModel,
    rescanLocalModels,
  } = useModelStore();

  const getModelStatus = (modelId: string): ModelCardStatus => {
    if (modelId in extractingModels) {
      return "extracting";
    }
    if (modelId in verifyingModels) {
      return "verifying";
    }
    if (modelId in downloadingModels) {
      return "downloading";
    }
    if (switchingModelId === modelId) {
      return "switching";
    }
    const model = models.find((m: ModelInfo) => m.id === modelId);
    if (!model?.is_downloaded) return "downloadable";
    return modelId === currentModel ? "active" : "available";
  };

  const handleModelSelect = async (modelId: string) => {
    setSwitchingModelId(modelId);
    try {
      if (!(await selectModel(modelId))) {
        toast.error(t("modelSelector.switchFailed"));
      }
    } finally {
      setSwitchingModelId(null);
    }
  };

  const handleModelDownload = useCallback(
    async (modelId: string) => {
      await downloadModel(modelId);
    },
    [downloadModel],
  );

  const handleModelDelete = useCallback(
    async (modelId: string) => {
      const model = models.find((m: ModelInfo) => m.id === modelId);
      const modelName = model?.name || modelId;
      const isActive = modelId === currentModel;

      const confirmed = await ask(
        isActive
          ? t("settings.models.deleteActiveConfirm", { modelName })
          : t("settings.models.deleteConfirm", { modelName }),
        {
          title: t("settings.models.deleteTitle"),
          kind: "warning",
        },
      );

      if (confirmed && !(await deleteModel(modelId))) {
        toast.error(t("settings.models.deleteError"));
      }
    },
    [models, currentModel, t, deleteModel],
  );

  const handleModelCancel = useCallback(
    async (modelId: string) => {
      await cancelDownload(modelId);
    },
    [cancelDownload],
  );

  const filteredModels = useMemo(() => {
    const query = modelSearchQuery.toLowerCase().trim();
    return models.filter((model: ModelInfo) => {
      // Hide deprecated legacy (.bin/ONNX) downloads unless already on disk.
      if (isLegacyModel(model) && !model.is_downloaded) return false;
      if (languageFilter !== "all") {
        if (!modelSupportsLanguage(model, languageFilter)) return false;
      }
      if (query) {
        const translatedName = getTranslatedModelName(model, t).toLowerCase();
        const translatedDesc = getTranslatedModelDescription(
          model,
          t,
        ).toLowerCase();
        if (
          !translatedName.includes(query) &&
          !translatedDesc.includes(query) &&
          !model.id.toLowerCase().includes(query)
        ) {
          return false;
        }
      }
      return true;
    });
  }, [models, languageFilter, modelSearchQuery, t]);

  const { downloadedModels, availableModels } = useMemo(() => {
    const downloaded: ModelInfo[] = [];
    const available: ModelInfo[] = [];

    for (const model of filteredModels) {
      if (
        model.is_custom ||
        model.is_downloaded ||
        model.id in downloadingModels ||
        model.id in extractingModels
      ) {
        downloaded.push(model);
      } else {
        available.push(model);
      }
    }

    downloaded.sort((a, b) => {
      if (a.id === currentModel) return -1;
      if (b.id === currentModel) return 1;
      if (a.is_custom !== b.is_custom) return a.is_custom ? 1 : -1;
      return 0;
    });

    return { downloadedModels: downloaded, availableModels: available };
  }, [filteredModels, downloadingModels, extractingModels, currentModel]);

  if (loading) {
    return (
      <div className="max-w-3xl w-full mx-auto">
        <div className="flex items-center justify-center py-16">
          <div className="w-8 h-8 border-2 border-logo-primary border-t-transparent rounded-full animate-spin" />
        </div>
      </div>
    );
  }

  return (
    <div className="max-w-3xl w-full mx-auto space-y-4">
      <div className="mb-4">
        <h1 className="text-xl font-semibold mb-2">
          {t("settings.models.title")}
        </h1>
        <div
          role="group"
          aria-label={t("settings.models.title")}
          className="flex gap-1 mt-3 p-0.5 bg-mid-gray/10 rounded-lg w-fit"
        >
          {(["transcription", "processing"] as const).map((tab) => (
            <button
              key={tab}
              type="button"
              aria-pressed={activeTab === tab}
              onClick={() => setActiveTab(tab)}
              className={`px-4 py-1.5 text-sm font-medium rounded-md transition-colors ${
                activeTab === tab
                  ? "bg-background text-text shadow-sm"
                  : "text-text/60 hover:text-text/70"
              }`}
            >
              {t(`settings.models.tabs.${tab}`)}
            </button>
          ))}
        </div>
      </div>

      {activeTab === "processing" && <ProcessingModelsSection />}

      {activeTab === "transcription" && (
        <div className="space-y-6">
          <div className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-sm font-medium text-text/60 shrink-0">
                {t("settings.models.yourModels")}
              </h2>
              <div className="flex items-center gap-2">
                <div className="relative">
                  <Search className="absolute start-2.5 top-1/2 -translate-y-1/2 h-3.5 w-3.5 text-text/60" />
                  <input
                    ref={searchInputRef}
                    type="text"
                    value={modelSearchQuery}
                    onChange={(e) => setModelSearchQuery(e.target.value)}
                    aria-label={t("settings.models.searchPlaceholder")}
                    placeholder={t("settings.models.searchPlaceholder")}
                    className="h-8 w-48 rounded-md border border-mid-gray/40 bg-background ps-8 pe-8 text-xs text-text placeholder:text-text/60 focus:outline-none focus:ring-1 focus:ring-logo-primary"
                  />
                  {modelSearchQuery && (
                    <button
                      onClick={() => {
                        setModelSearchQuery("");
                        searchInputRef.current?.focus();
                      }}
                      className="absolute end-2 top-1/2 -translate-y-1/2 text-text/60 hover:text-text/70"
                      aria-label={t("common.clear")}
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
                <LanguageFilterDropdown
                  value={languageFilter}
                  onChange={setLanguageFilter}
                />
                <button
                  type="button"
                  onClick={() => void rescanLocalModels()}
                  disabled={isRescanning}
                  aria-label={t("settings.models.rescan.label")}
                  title={t("settings.models.rescan.tooltip")}
                  className="flex h-8 w-8 items-center justify-center rounded-md bg-mid-gray/10 transition-colors hover:bg-mid-gray/20 disabled:opacity-40"
                >
                  <RefreshCcw
                    className={`h-3.5 w-3.5 ${isRescanning ? "animate-spin" : ""}`}
                    aria-hidden="true"
                  />
                </button>
              </div>
            </div>
            {filteredModels.length === 0 && (
              <p role="status" className="text-center py-8 text-text/60">
                {t("settings.models.noModelsMatch")}
              </p>
            )}
            {downloadedModels.map((model: ModelInfo) => (
              <ModelCard
                key={model.id}
                model={model}
                status={getModelStatus(model.id)}
                onSelect={handleModelSelect}
                onDownload={handleModelDownload}
                onDelete={handleModelDelete}
                onCancel={handleModelCancel}
                downloadProgress={downloadProgress[model.id]?.percentage}
                downloadSpeed={downloadStats[model.id]?.speed}
                showRecommended={true}
              />
            ))}
          </div>

          {availableModels.length > 0 && (
            <div className="space-y-3">
              <h2 className="text-sm font-medium text-text/60">
                {t("settings.models.availableModels")}
              </h2>
              {availableModels.map((model: ModelInfo) => (
                <ModelCard
                  key={model.id}
                  model={model}
                  status={getModelStatus(model.id)}
                  onSelect={handleModelSelect}
                  onDownload={handleModelDownload}
                  onDelete={handleModelDelete}
                  onCancel={handleModelCancel}
                  downloadProgress={downloadProgress[model.id]?.percentage}
                  downloadSpeed={downloadStats[model.id]?.speed}
                  showRecommended={true}
                />
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
};
