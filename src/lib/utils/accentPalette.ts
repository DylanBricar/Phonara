import type { AccentColor } from "@/bindings";

export interface AccentPalette {
  lightPrimary: string;
  lightStroke: string;
  darkPrimary: string;
  darkStroke: string;
  /** Surface that carries white text. */
  ui: string;
}

const LIGHT_BACKGROUND = "#fbfbfb";
const DARK_BACKGROUND = "#2c2b29";
const WHITE = "#ffffff";
/** WCAG AA for normal text. */
const MIN_TEXT_CONTRAST = 4.5;
const SHADE_STEP = 0.04;

const palette = (
  lightPrimary: string,
  lightStroke: string,
  darkPrimary: string,
  darkStroke: string,
  ui: string,
): AccentPalette => ({
  lightPrimary,
  lightStroke,
  darkPrimary,
  darkStroke,
  ui,
});

const ACCENT_PALETTES: Record<Exclude<AccentColor, "system">, AccentPalette> = {
  blue: palette("#5b9bf5", "#1e3a5f", "#6aa3f7", "#b8d4fc", "#4a7fd4"),
  green: palette("#34c759", "#1a5e2a", "#4ade80", "#a7f3d0", "#2d9e4a"),
  red: palette("#ff3b30", "#7a1a14", "#f87171", "#fecaca", "#dc2626"),
  purple: palette("#af52de", "#4a1d6e", "#c084fc", "#e9d5ff", "#9333ea"),
  orange: palette("#ff9500", "#7a4800", "#fb923c", "#fed7aa", "#ea7e00"),
  pink: palette("#ff2d55", "#7a1529", "#f472b6", "#fbcfe8", "#e11d48"),
  teal: palette("#30b0c7", "#16535e", "#5eead4", "#a7f3d0", "#0d9488"),
  yellow: palette("#e6b800", "#6e5800", "#facc15", "#fef08a", "#ca8a04"),
};

type Rgb = readonly [number, number, number];

const toRgb = (hex: string): Rgb => [
  parseInt(hex.slice(1, 3), 16),
  parseInt(hex.slice(3, 5), 16),
  parseInt(hex.slice(5, 7), 16),
];

const toHex = (rgb: Rgb): string =>
  `#${rgb
    .map((value) =>
      Math.min(255, Math.max(0, Math.round(value)))
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;

const luminance = (hex: string): number => {
  const [r, g, b] = toRgb(hex).map((value) => {
    const channel = value / 255;
    return channel <= 0.04045
      ? channel / 12.92
      : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};

export const contrastRatio = (a: string, b: string): number => {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
};

/** Moves `color` towards black or white until it is readable on `other`. */
const readableOn = (color: string, other: string, target: number): string => {
  let current = color;
  for (let step = 1; step <= 1 / SHADE_STEP; step++) {
    if (contrastRatio(current, other) >= MIN_TEXT_CONTRAST) return current;
    const amount = step * SHADE_STEP;
    const [r, g, b] = toRgb(color);
    const mix = (value: number) => value + (target - value) * amount;
    current = toHex([mix(r), mix(g), mix(b)]);
  }
  return current;
};

const paletteFromHex = (hex: string): AccentPalette => {
  const [r, g, b] = toRgb(hex);
  const map = (change: (value: number) => number) =>
    toHex([change(r), change(g), change(b)]);
  return {
    lightPrimary: hex,
    lightStroke: map((value) => value * 0.4),
    darkPrimary: map((value) => value * 1.15),
    darkStroke: map((value) => value * 0.7 + 76),
    ui: map((value) => value * 0.85),
  };
};

export const accentPalette = (
  accent: AccentColor,
  systemColor: string | null,
): AccentPalette => {
  if (accent !== "system") return ACCENT_PALETTES[accent];
  return systemColor ? paletteFromHex(systemColor) : ACCENT_PALETTES.blue;
};

/** CSS variables of the accent, for the light or the dark theme. */
export const accentVariables = (
  colors: AccentPalette,
  isDark: boolean,
): Record<string, string> => {
  const primary = isDark ? colors.darkPrimary : colors.lightPrimary;
  return {
    "--color-logo-primary": primary,
    "--color-logo-stroke": isDark ? colors.darkStroke : colors.lightStroke,
    "--color-accent-text": isDark
      ? readableOn(primary, DARK_BACKGROUND, 255)
      : readableOn(primary, LIGHT_BACKGROUND, 0),
    "--color-background-ui": readableOn(colors.ui, WHITE, 0),
  };
};
