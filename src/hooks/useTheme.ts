import { useEffect, useState } from "react";
import { useSettingsStore } from "../stores/settingsStore";
import { commands } from "@/bindings";
import type { ThemeMode } from "@/bindings";
import { accentPalette, accentVariables } from "@/lib/utils/accentPalette";
import { applyTheme } from "@/lib/utils/theme";

export function useTheme() {
  const settings = useSettingsStore((s) => s.settings);
  const [systemAccentColor, setSystemAccentColor] = useState<string | null>(
    null,
  );
  const [systemIsDark, setSystemIsDark] = useState(
    () => window.matchMedia("(prefers-color-scheme: dark)").matches,
  );

  useEffect(() => {
    commands.getSystemAccentColor().then(
      (color) => {
        if (color) setSystemAccentColor(color);
      },
      (error) => console.warn("Failed to read the system accent:", error),
    );
  }, []);

  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const handler = (e: MediaQueryListEvent) => setSystemIsDark(e.matches);
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  }, []);

  useEffect(() => {
    if (!settings) return;

    const themeMode: ThemeMode = settings.theme_mode ?? "system";
    applyTheme(themeMode);

    const isDark =
      themeMode === "dark" || (themeMode === "system" && systemIsDark);
    const variables = accentVariables(
      accentPalette(settings.accent_color ?? "system", systemAccentColor),
      isDark,
    );
    for (const [name, value] of Object.entries(variables)) {
      document.documentElement.style.setProperty(name, value);
    }
  }, [
    settings?.theme_mode,
    settings?.accent_color,
    systemAccentColor,
    systemIsDark,
  ]);
}
