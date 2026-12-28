import React, { useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
  Cog,
  FlaskConical,
  History,
  Info,
  Sparkles,
  Cpu,
  Palette,
  X,
} from "lucide-react";
import { platform } from "@tauri-apps/plugin-os";
import type { LucideProps } from "lucide-react";
import { commands } from "@/bindings";
import PhonaraTextLogo from "./icons/PhonaraTextLogo";
import PhonaraHand from "./icons/PhonaraHand";
import { useSettingsStore } from "../stores/settingsStore";
import {
  GeneralSettings,
  AdvancedSettings,
  HistorySettings,
  DebugSettings,
  AboutSettings,
  PostProcessingSettings,
  ModelsSettings,
  AppearanceSettings,
} from "./settings";

export type SidebarSection = keyof typeof SECTIONS_CONFIG;

interface SectionConfig {
  labelKey: string;
  icon: React.ComponentType<LucideProps>;
  component: React.ComponentType;
  debugOnly?: boolean;
  enabled?: (settings: import("../bindings").AppSettings | null) => boolean;
}

export const SECTIONS_CONFIG = {
  general: {
    labelKey: "sidebar.general",
    icon: PhonaraHand,
    component: GeneralSettings,
  },
  history: {
    labelKey: "sidebar.history",
    icon: History,
    component: HistorySettings,
    enabled: () => true,
  },
  models: {
    labelKey: "sidebar.models",
    icon: Cpu,
    component: ModelsSettings,
  },
  appearance: {
    labelKey: "sidebar.appearance",
    icon: Palette,
    component: AppearanceSettings,
  },
  advanced: {
    labelKey: "sidebar.advanced",
    icon: Cog,
    component: AdvancedSettings,
  },
  postprocessing: {
    labelKey: "sidebar.postProcessing",
    icon: Sparkles,
    component: PostProcessingSettings,
    enabled: (settings) => settings?.post_process_enabled ?? false,
  },
  debug: {
    labelKey: "sidebar.debug",
    icon: FlaskConical,
    component: DebugSettings,
    debugOnly: true,
  },
  about: {
    labelKey: "sidebar.about",
    icon: Info,
    component: AboutSettings,
  },
} as const satisfies Record<string, SectionConfig>;

interface SidebarProps {
  activeSection: SidebarSection;
  onSectionChange: (section: SidebarSection) => void;
}

const TAB_STEPS: Record<string, number> = { ArrowDown: 1, ArrowUp: -1 };

/** Arrow keys open the neighbouring section, as in any list of tabs. */
const moveTabFocus = (event: React.KeyboardEvent<HTMLDivElement>) => {
  const step = TAB_STEPS[event.key];
  if (!step) return;
  const tabs = Array.from(
    event.currentTarget.querySelectorAll<HTMLElement>('[role="tab"]'),
  );
  const current = tabs.indexOf(event.target as HTMLElement);
  const next = tabs[(current + step + tabs.length) % tabs.length];
  event.preventDefault();
  next.focus();
  next.click();
};

export const Sidebar: React.FC<SidebarProps> = ({
  activeSection,
  onSectionChange,
}) => {
  const { t } = useTranslation();
  const settings = useSettingsStore((state) => state.settings);

  const availableSections = useMemo(
    () =>
      Object.entries(SECTIONS_CONFIG)
        .filter(([, config]) => {
          if ("debugOnly" in config && config.debugOnly) {
            return settings?.debug_mode ?? false;
          }
          return !("enabled" in config) || config.enabled(settings);
        })
        .map(([id, config]) => ({ id: id as SidebarSection, ...config })),
    [settings],
  );

  return (
    <nav className="flex flex-col w-48 h-full border-e border-mid-gray/20 items-center px-2">
      <PhonaraTextLogo width={120} className="m-4 flex justify-center" />
      <div
        className="flex flex-col w-full items-center gap-1 pt-2 border-t border-mid-gray/20"
        role="tablist"
        aria-orientation="vertical"
        onKeyDown={moveTabFocus}
      >
        {availableSections.map((section) => {
          const Icon = section.icon;
          const isActive = activeSection === section.id;

          return (
            <button
              key={section.id}
              type="button"
              role="tab"
              aria-selected={isActive}
              tabIndex={isActive ? 0 : -1}
              className={`flex gap-2 items-center p-2 w-full rounded-lg cursor-pointer transition-colors ${
                isActive
                  ? "bg-background-ui text-white"
                  : "hover:bg-mid-gray/20 hover:opacity-100 opacity-85"
              }`}
              onClick={() => onSectionChange(section.id)}
            >
              <Icon width={24} height={24} className="shrink-0" />
              <span
                className="text-sm font-medium truncate"
                title={t(section.labelKey)}
              >
                {t(section.labelKey)}
              </span>
            </button>
          );
        })}
      </div>
      {platform() === "linux" && (
        <button
          type="button"
          className="mt-auto mb-2 flex gap-2 items-center p-2 w-full text-start rounded-lg cursor-pointer transition-colors hover:bg-mid-gray/20 hover:opacity-100 opacity-85 focus-visible:bg-logo-primary/80 focus-visible:opacity-100 focus-visible:outline-none"
          title={t("common.close")}
          onClick={() => {
            commands.hideMainWindowCommand().catch((error) => {
              console.error("Failed to close main window:", error);
            });
          }}
        >
          <X width={24} height={24} className="shrink-0" />
          <span className="text-sm font-medium truncate">
            {t("common.close")}
          </span>
        </button>
      )}
    </nav>
  );
};
