import { describe, expect, test } from "bun:test";
import type { AccentColor } from "../../src/bindings";
import {
  accentPalette,
  accentVariables,
  contrastRatio,
} from "../../src/lib/utils/accentPalette";

const accents: AccentColor[] = [
  "blue",
  "green",
  "red",
  "purple",
  "orange",
  "pink",
  "teal",
  "yellow",
];

describe("accent colours stay readable", () => {
  const cases = [
    ...accents.map((accent) => [accent, null] as const),
    ...["#ffff00", "#000000", "#ffffff"].map((hex) => ["system", hex] as const),
  ];

  test.each(cases)("%s %s", (accent, systemColor) => {
    const colors = accentPalette(accent, systemColor);
    for (const [isDark, background] of [
      [false, "#fbfbfb"],
      [true, "#2c2b29"],
    ] as const) {
      const variables = accentVariables(colors, isDark);
      expect(
        contrastRatio(variables["--color-accent-text"], background),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrastRatio(variables["--color-background-ui"], "#ffffff"),
      ).toBeGreaterThanOrEqual(4.5);
    }
  });

  test("falls back to blue without a system accent", () => {
    expect(accentPalette("system", null)).toEqual(accentPalette("blue", null));
  });
});
