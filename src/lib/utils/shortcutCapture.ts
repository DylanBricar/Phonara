const MODIFIERS = new Set([
  "ctrl",
  "control",
  "shift",
  "alt",
  "option",
  "meta",
  "command",
  "cmd",
  "super",
  "win",
  "windows",
]);

/** Joins captured keys, modifiers first. */
export const joinShortcut = (keys: readonly string[]): string => {
  const isModifier = (key: string) => MODIFIERS.has(key.toLowerCase());
  return [
    ...keys.filter(isModifier),
    ...keys.filter((key) => !isModifier(key)),
  ].join("+");
};

export interface CaptureStep<S> {
  state: S;
  /** Keys to show while the capture goes on. */
  display: string;
  /** Set once the shortcut is complete. */
  shortcut?: string;
}

export interface WebCapture {
  pressed: readonly string[];
  recorded: readonly string[];
}

export const EMPTY_WEB_CAPTURE: WebCapture = { pressed: [], recorded: [] };

/** Keys seen by the webview: complete once every key is released. */
export const captureWebKey = (
  { pressed, recorded }: WebCapture,
  key: string,
  isDown: boolean,
): CaptureStep<WebCapture> => {
  if (isDown) {
    const state = {
      pressed: pressed.includes(key) ? pressed : [...pressed, key],
      recorded: recorded.includes(key) ? recorded : [...recorded, key],
    };
    return { state, display: joinShortcut(state.recorded) };
  }
  const state = { pressed: pressed.filter((k) => k !== key), recorded };
  const display = joinShortcut(recorded);
  const isComplete = state.pressed.length === 0 && recorded.length > 0;
  return { state, display, shortcut: isComplete ? display : undefined };
};

export interface NativeKeyEvent {
  modifiers: string[];
  key: string | null;
  is_key_down: boolean;
  hotkey_string: string;
}

export interface NativeCapture {
  keyed: string;
  modifiersOnly: string;
  /** The key that started the capture is still down: ignore its release. */
  ignoreRelease: boolean;
}

/**
 * Keys seen by the native listener. A combination is complete on the release
 * of its main key, a modifier-only shortcut once every modifier is released.
 * Committing on the first release saved just the modifier whenever the key
 * event never arrived, e.g. while macOS Secure Input is active (issue #1578).
 */
export const captureNativeKey = (
  state: NativeCapture,
  event: NativeKeyEvent,
): CaptureStep<NativeCapture> => {
  const { hotkey_string: hotkey, is_key_down: isDown, key, modifiers } = event;
  const display = state.keyed || state.modifiersOnly;
  if (isDown) {
    if (!hotkey) return { state, display };
    const next = {
      keyed: key ? hotkey : state.keyed,
      modifiersOnly: key ? state.modifiersOnly : hotkey,
      ignoreRelease: false,
    };
    return { state: next, display: hotkey };
  }
  if (key) {
    if (state.ignoreRelease) {
      return { state: { ...state, ignoreRelease: false }, display };
    }
    return { state, display, shortcut: state.keyed || hotkey || undefined };
  }
  const isComplete =
    modifiers.length === 0 && !state.keyed && state.modifiersOnly !== "";
  return {
    state,
    display,
    shortcut: isComplete ? state.modifiersOnly : undefined,
  };
};
