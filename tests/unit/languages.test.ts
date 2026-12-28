import { expect, test } from "bun:test";
import {
  getUniqueCapabilityLanguages,
  recognitionLanguage,
  supportsLanguageCode,
} from "../../src/lib/constants/languages";

test("collapses regions, scripts and aliases to one recognition code", () => {
  expect(recognitionLanguage("en-US")).toBe("en");
  expect(recognitionLanguage("zh-Hant")).toBe("zh");
  expect(recognitionLanguage("nb")).toBe("no");
  expect(recognitionLanguage("fil")).toBe("tl");
});

test("matches a model code with the language picked by the user", () => {
  expect(supportsLanguageCode(["nb", "en-US"], "no")).toBe(true);
  expect(supportsLanguageCode(["nb", "en-US"], "nn")).toBe(false);
});

test("counts one language once, whatever its variants", () => {
  expect(getUniqueCapabilityLanguages(["en-US", "en-GB", "nb", "no"])).toEqual([
    "en",
    "no",
  ]);
});
