import { expect, test } from "bun:test";
import { languageName } from "../../src/lib/utils/languageName";

test("writes a language in the language of the interface", () => {
  expect(languageName("de", "fr")).toBe("Allemand");
  expect(languageName("de", "en")).toBe("German");
});

test("falls back to the English label, then to the code", () => {
  expect(languageName("de", "not a locale")).toBe("German");
  expect(languageName("zz-unknown-code", "en")).toBe("zz-unknown-code");
});
