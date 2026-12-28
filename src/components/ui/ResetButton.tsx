import React, { useId } from "react";
import { useTranslation } from "react-i18next";
import ResetIcon from "../icons/ResetIcon";
import { useSettingLabelId } from "./settingLabel";

interface ResetButtonProps {
  onClick: () => void;
  disabled?: boolean;
  className?: string;
}

export const ResetButton: React.FC<ResetButtonProps> = React.memo(
  ({ onClick, disabled = false, className = "" }) => {
    const { t } = useTranslation();
    const id = useId();
    const settingLabelId = useSettingLabelId();

    return (
      <button
        type="button"
        id={id}
        aria-label={t("common.reset")}
        aria-labelledby={settingLabelId ? `${id} ${settingLabelId}` : undefined}
        title={t("common.reset")}
        className={`p-1 rounded-md border border-transparent transition-all duration-150 focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary ${
          disabled
            ? "opacity-50 cursor-not-allowed text-text/60"
            : "hover:bg-logo-primary/30 active:bg-logo-primary/50 active:translate-y-[1px] hover:cursor-pointer hover:border-logo-primary text-text/80"
        } ${className}`}
        onClick={onClick}
        disabled={disabled}
      >
        <ResetIcon />
      </button>
    );
  },
);
