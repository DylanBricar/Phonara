import React, { useId } from "react";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { useOsType } from "../../hooks/useOsType";
import { useSettings } from "../../hooks/useSettings";
import { useShortcutCapture } from "../../hooks/useShortcutCapture";
import { formatKeyCombination } from "../../lib/utils/keyboard";
import { SECURE_INPUT_HELP_URL } from "../SecureInputWarning";
import { ResetButton } from "../ui/ResetButton";
import { SettingContainer } from "../ui/SettingContainer";

interface ShortcutInputProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
  shortcutId: string;
  disabled?: boolean;
}

const useShortcutErrorToast = () => {
  const { t } = useTranslation();
  return (error: unknown) => {
    const message = error instanceof Error ? error.message : String(error);
    if (message.includes("secure-input-active")) {
      toast.error(t("secureInput.recorderBlocked"), {
        action: {
          label: t("secureInput.learnMore"),
          onClick: () => openUrl(SECURE_INPUT_HELP_URL),
        },
      });
    } else if (message.includes("shortcut-in-use")) {
      toast.error(t("settings.general.shortcut.errors.inUse"));
    } else {
      toast.error(
        t("settings.general.shortcut.errors.set", { error: message }),
      );
    }
  };
};

export const ShortcutInput: React.FC<ShortcutInputProps> = ({
  descriptionMode = "tooltip",
  grouped = false,
  shortcutId,
  disabled = false,
}) => {
  const { t } = useTranslation();
  const { getSetting, updateBinding, resetBinding, isUpdating, isLoading } =
    useSettings();
  const osType = useOsType();
  const hintId = useId();
  const showError = useShortcutErrorToast();
  const { buttonRef, isCapturing, keys, start } = useShortcutCapture({
    native: getSetting("keyboard_implementation") === "phonara_keys",
    shortcutId,
    save: (shortcut) => updateBinding(shortcutId, shortcut),
    onError: showError,
  });

  const bindings = getSetting("bindings") ?? {};
  const binding = bindings[shortcutId];
  if (isLoading || !binding) {
    const isMissing = !isLoading && Object.keys(bindings).length > 0;
    return (
      <SettingContainer
        title={t("settings.general.shortcut.title")}
        description={t(
          isMissing
            ? "settings.general.shortcut.notFound"
            : "settings.general.shortcut.description",
        )}
        descriptionMode={descriptionMode}
        grouped={grouped}
      >
        <div className="text-sm text-text/60">
          {t(
            isLoading
              ? "settings.general.shortcut.loading"
              : "settings.general.shortcut.none",
          )}
        </div>
      </SettingContainer>
    );
  }

  const name = t(
    `settings.general.shortcut.bindings.${shortcutId}.name`,
    binding.name,
  );
  const savedKeys = binding.current_binding.trim()
    ? formatKeyCombination(binding.current_binding, osType)
    : t("settings.general.shortcut.clickToSet");
  const capturedKeys = keys
    ? formatKeyCombination(keys, osType)
    : t("settings.general.shortcut.pressKeys");
  const display = isCapturing ? capturedKeys : savedKeys;

  return (
    <SettingContainer
      title={name}
      description={t(
        `settings.general.shortcut.bindings.${shortcutId}.description`,
        binding.description,
      )}
      descriptionMode={descriptionMode}
      grouped={grouped}
      disabled={disabled}
      layout="horizontal"
    >
      <div className="flex items-center space-x-1">
        <button
          type="button"
          ref={buttonRef}
          disabled={disabled}
          aria-label={`${name}: ${display}`}
          aria-describedby={isCapturing ? hintId : undefined}
          data-keyboard-capture={isCapturing ? "true" : undefined}
          onClick={isCapturing ? undefined : start}
          className={`px-2 py-1 text-sm font-semibold border rounded-md focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary disabled:cursor-not-allowed disabled:opacity-50 ${
            isCapturing
              ? "border-logo-primary bg-logo-primary/30"
              : "cursor-pointer bg-mid-gray/10 border-mid-gray/80 hover:bg-logo-primary/10 hover:border-logo-primary"
          }`}
        >
          {display}
        </button>
        <span id={hintId} role="status" className="sr-only">
          {isCapturing ? t("settings.general.shortcut.captureHint") : ""}
        </span>
        <ResetButton
          onClick={() => void resetBinding(shortcutId).catch(showError)}
          disabled={disabled || isUpdating(`binding_${shortcutId}`)}
        />
      </div>
    </SettingContainer>
  );
};
