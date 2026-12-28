import { useCallback, useEffect, useRef, useState } from "react";
import type { MouseEvent as ReactMouseEvent } from "react";
import { listen } from "@tauri-apps/api/event";
import { commands } from "@/bindings";
import { getKeyName, normalizeKey } from "@/lib/utils/keyboard";
import {
  captureNativeKey,
  captureWebKey,
  EMPTY_WEB_CAPTURE,
  type NativeKeyEvent,
} from "@/lib/utils/shortcutCapture";
import { useOsType } from "./useOsType";

/** The backend gives the shortcuts back after the same delay. */
const CAPTURE_TIMEOUT_MS = 30_000;

interface ShortcutCaptureOptions {
  /** Capture through the native listener instead of the webview. */
  native: boolean;
  shortcutId: string;
  save: (shortcut: string) => Promise<void>;
  onError: (error: unknown) => void;
}

const suspendShortcuts = async (native: boolean, shortcutId: string) => {
  const result = native
    ? await commands.startPhonaraKeysRecording(shortcutId)
    : await commands.suspendAllBindings();
  if (result.status === "error") throw new Error(result.error);
};

const resumeShortcuts = async (native: boolean) => {
  try {
    if (native) await commands.stopPhonaraKeysRecording();
    else await commands.resumeAllBindings();
  } catch (error) {
    console.error("Failed to resume the shortcuts:", error);
  }
};

/**
 * Captures one shortcut. Every way out (keys released, Escape, click
 * elsewhere, window blur, timeout, unmount) gives the shortcuts back.
 */
export const useShortcutCapture = ({
  native,
  shortcutId,
  save,
  onError,
}: ShortcutCaptureOptions) => {
  const osType = useOsType();
  const [isCapturing, setIsCapturing] = useState(false);
  const [keys, setKeys] = useState("");
  const buttonRef = useRef<HTMLButtonElement>(null);
  const isMountedRef = useRef(false);
  const isStartingRef = useRef(false);
  const startedByKeyboardRef = useRef(false);
  const callbacksRef = useRef({ save, onError });
  callbacksRef.current = { save, onError };

  useEffect(() => {
    isMountedRef.current = true;
    return () => {
      isMountedRef.current = false;
    };
  }, []);

  const start = useCallback(
    async (event: ReactMouseEvent) => {
      if (isStartingRef.current) return;
      isStartingRef.current = true;
      startedByKeyboardRef.current = event.detail === 0;
      try {
        await suspendShortcuts(native, shortcutId);
        if (isMountedRef.current) {
          setKeys("");
          setIsCapturing(true);
        } else {
          await resumeShortcuts(native);
        }
      } catch (error) {
        callbacksRef.current.onError(error);
      } finally {
        isStartingRef.current = false;
      }
    },
    [native, shortcutId],
  );

  useEffect(() => {
    if (!isCapturing) return;

    let isFinished = false;
    const finish = async (shortcut?: string) => {
      if (isFinished) return;
      isFinished = true;
      if (shortcut) {
        try {
          await callbacksRef.current.save(shortcut);
        } catch (error) {
          callbacksRef.current.onError(error);
        }
      }
      await resumeShortcuts(native);
      setIsCapturing(false);
    };
    const cancel = () => void finish();

    let webCapture = EMPTY_WEB_CAPTURE;
    // Escape is the usual shortcut for the cancel action, so it stays
    // available there.
    const isDismissal = (event: KeyboardEvent) =>
      event.key === "Escape" && shortcutId !== "cancel";

    const handleKey = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat || isFinished) return;
      if (isDismissal(event)) {
        cancel();
        return;
      }
      if (native) return;
      const key = normalizeKey(getKeyName(event, osType));
      const step = captureWebKey(webCapture, key, event.type === "keydown");
      webCapture = step.state;
      setKeys(step.display);
      if (step.shortcut) void finish(step.shortcut);
    };
    const handleClick = (event: MouseEvent) => {
      if (!buttonRef.current?.contains(event.target as Node)) cancel();
    };

    let nativeCapture = {
      keyed: "",
      modifiersOnly: "",
      ignoreRelease: startedByKeyboardRef.current,
    };
    const stopListening = native
      ? listen<NativeKeyEvent>("phonara-keys-event", ({ payload }) => {
          if (isFinished) return;
          if (payload.key === "escape" && shortcutId !== "cancel") {
            cancel();
            return;
          }
          const step = captureNativeKey(nativeCapture, payload);
          nativeCapture = step.state;
          setKeys(step.display);
          if (step.shortcut) void finish(step.shortcut);
        })
      : undefined;

    const timeout = setTimeout(cancel, CAPTURE_TIMEOUT_MS);
    window.addEventListener("keydown", handleKey, true);
    window.addEventListener("keyup", handleKey, true);
    window.addEventListener("click", handleClick);
    window.addEventListener("blur", cancel);
    return () => {
      clearTimeout(timeout);
      window.removeEventListener("keydown", handleKey, true);
      window.removeEventListener("keyup", handleKey, true);
      window.removeEventListener("click", handleClick);
      window.removeEventListener("blur", cancel);
      void stopListening?.then((unlisten) => unlisten());
      cancel();
    };
  }, [isCapturing, native, osType, shortcutId]);

  return { buttonRef, isCapturing, keys, start };
};
