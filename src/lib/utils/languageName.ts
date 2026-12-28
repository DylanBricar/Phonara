import { getLanguageLabel } from "../constants/languages";

/** Name of a spoken language, written in the language of the interface. */
export const languageName = (code: string, locale: string): string => {
  const fallback = getLanguageLabel(code) ?? code;
  try {
    const names = new Intl.DisplayNames([locale], {
      type: "language",
      fallback: "none",
    });
    const name = names.of(code);
    if (!name) return fallback;
    return name.charAt(0).toLocaleUpperCase(locale) + name.slice(1);
  } catch {
    // The webview does not know this locale or this code.
    return fallback;
  }
};
