import React, { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { ModelInfo } from "@/bindings";
import {
  getTranslatedModelName,
  getTranslatedModelDescription,
} from "../../lib/utils/modelTranslation";
import { moveOptionFocus } from "../../lib/utils/listbox";

interface ModelDropdownProps {
  models: ModelInfo[];
  currentModelId: string;
  onModelSelect: (modelId: string) => void;
}

const ModelDropdown: React.FC<ModelDropdownProps> = ({
  models,
  currentModelId,
  onModelSelect,
}) => {
  const { t } = useTranslation();
  const listRef = useRef<HTMLDivElement>(null);
  const downloadedModels = models.filter((model) => model.is_downloaded);

  useEffect(() => {
    listRef.current
      ?.querySelector<HTMLElement>(
        '[aria-selected="true"], [role="option"]:first-child',
      )
      ?.focus();
  }, []);

  return (
    <div className="absolute bottom-full start-0 mb-2 w-64 max-h-[60vh] overflow-y-auto bg-background border border-mid-gray/20 rounded-lg shadow-lg py-2 z-50">
      {downloadedModels.length > 0 ? (
        <div
          ref={listRef}
          role="listbox"
          aria-label={t("settings.models.yourModels")}
          onKeyDown={moveOptionFocus}
        >
          {downloadedModels.map((model) => (
            <button
              key={model.id}
              type="button"
              role="option"
              aria-selected={currentModelId === model.id}
              onClick={() => onModelSelect(model.id)}
              className={`w-full px-3 py-2 text-start hover:bg-mid-gray/10 transition-colors cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-logo-primary ${
                currentModelId === model.id
                  ? "bg-logo-primary/10 text-accent-text"
                  : ""
              }`}
            >
              <div className="flex items-center justify-between">
                <div>
                  <div className="text-sm text-text/80">
                    {getTranslatedModelName(model, t)}
                    {model.is_custom && (
                      <span className="ms-1.5 text-xs font-medium text-text/60 uppercase">
                        {t("modelSelector.custom")}
                      </span>
                    )}
                    {model.supports_streaming && (
                      <span className="ms-1.5 text-xs font-medium text-accent-text uppercase">
                        {t("modelSelector.streaming")}
                      </span>
                    )}
                  </div>
                  <div className="text-xs text-text/60 italic pe-4">
                    {getTranslatedModelDescription(model, t)}
                  </div>
                </div>
                {currentModelId === model.id && (
                  <div className="text-xs text-accent-text">
                    {t("modelSelector.active")}
                  </div>
                )}
              </div>
            </button>
          ))}
        </div>
      ) : (
        <div className="px-3 py-2 text-sm text-text/60">
          {t("modelSelector.noModelsAvailable")}
        </div>
      )}
    </div>
  );
};

export default ModelDropdown;
