import { describe, expect, test } from "bun:test";
import {
  captureNativeKey,
  captureWebKey,
  EMPTY_WEB_CAPTURE,
  joinShortcut,
  type NativeCapture,
} from "../../src/lib/utils/shortcutCapture";

const idle: NativeCapture = {
  keyed: "",
  modifiersOnly: "",
  ignoreRelease: false,
};
const native = (
  hotkey: string,
  isDown: boolean,
  key: string | null,
  modifiers: string[] = [],
) => ({ hotkey_string: hotkey, is_key_down: isDown, key, modifiers });

describe("webview capture", () => {
  test("puts the modifiers first", () => {
    expect(joinShortcut(["space", "shift", "ctrl"])).toBe("shift+ctrl+space");
  });

  test("completes only once every key is released", () => {
    const first = captureWebKey(EMPTY_WEB_CAPTURE, "ctrl", true);
    const second = captureWebKey(first.state, "k", true);
    const third = captureWebKey(second.state, "ctrl", false);
    expect(third.shortcut).toBeUndefined();
    expect(captureWebKey(third.state, "k", false).shortcut).toBe("ctrl+k");
  });

  test("ignores the release of the key that opened the capture", () => {
    const step = captureWebKey(EMPTY_WEB_CAPTURE, "enter", false);
    expect(step.shortcut).toBeUndefined();
  });
});

describe("native capture", () => {
  test("keeps the whole combination when the modifier is released first", () => {
    const modifier = captureNativeKey(
      idle,
      native("option", true, null, ["option"]),
    );
    const keyed = captureNativeKey(
      modifier.state,
      native("option+space", true, "space", ["option"]),
    );
    const released = captureNativeKey(keyed.state, native("", false, null));
    expect(released.shortcut).toBeUndefined();
    expect(
      captureNativeKey(released.state, native("space", false, "space"))
        .shortcut,
    ).toBe("option+space");
  });

  test("accepts a shortcut made of modifiers once all are released", () => {
    const down = captureNativeKey(
      idle,
      native("ctrl+shift", true, null, ["ctrl", "shift"]),
    );
    const partial = captureNativeKey(
      down.state,
      native("ctrl", false, null, ["ctrl"]),
    );
    expect(partial.shortcut).toBeUndefined();
    expect(
      captureNativeKey(partial.state, native("", false, null)).shortcut,
    ).toBe("ctrl+shift");
  });

  test("ignores the release of the key that opened the capture", () => {
    const step = captureNativeKey(
      { ...idle, ignoreRelease: true },
      native("enter", false, "enter"),
    );
    expect(step.shortcut).toBeUndefined();
    expect(step.state.ignoreRelease).toBe(false);
  });
});
