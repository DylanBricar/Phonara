import React, { useId } from "react";
import { InfoTip } from "./InfoTip";
import { SettingLabelContext } from "./settingLabel";

interface SettingContainerProps {
  title: string;
  description: string;
  children: React.ReactNode;
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
  layout?: "horizontal" | "stacked";
  disabled?: boolean;
  tooltipPosition?: "top" | "bottom";
}

export const SettingContainer: React.FC<SettingContainerProps> = ({
  title,
  description,
  children,
  descriptionMode = "tooltip",
  grouped = false,
  layout = "horizontal",
  disabled = false,
  tooltipPosition = "top",
}) => {
  const titleId = useId();
  const stacked = layout === "stacked";
  const dimmed = disabled ? "opacity-50" : "";
  const heading = (
    <h3 id={titleId} className={`text-sm font-medium ${dimmed}`}>
      {title}
    </h3>
  );

  return (
    <SettingLabelContext.Provider value={titleId}>
      <div
        className={[
          "px-4 p-2",
          stacked ? "" : "flex items-center justify-between min-h-12",
          grouped ? "" : "rounded-lg border border-mid-gray/20",
        ].join(" ")}
      >
        <div className={stacked ? "mb-2" : "max-w-2/3"}>
          {descriptionMode === "tooltip" ? (
            <div className="flex items-center gap-2">
              {heading}
              <InfoTip
                text={description}
                position={stacked ? "top" : tooltipPosition}
              />
            </div>
          ) : (
            <>
              {heading}
              <p className={`text-sm ${dimmed}`}>{description}</p>
            </>
          )}
        </div>
        <div className={stacked ? "w-full" : "relative"}>{children}</div>
      </div>
    </SettingLabelContext.Provider>
  );
};
