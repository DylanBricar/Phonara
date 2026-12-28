import type { Page } from "@playwright/test";

export interface TauriCall {
  command: string;
  args: Record<string, unknown>;
}

interface TauriMockOptions {
  settings?: Record<string, unknown>;
  /** Fixed answers by command name. */
  answers?: Record<string, unknown>;
  /** Commands that fail, with their error. */
  failures?: Record<string, string>;
  platform?: "linux" | "macos";
}

declare global {
  interface Window {
    tauriMock: {
      calls: TauriCall[];
      answers: Record<string, unknown>;
      failures: Record<string, string>;
      emit: (event: string, payload: unknown) => void;
    };
  }
}

const binding = (id: string, keys: string) => ({
  id,
  name: id,
  description: id,
  default_binding: keys,
  current_binding: keys,
});

export const BINDINGS = {
  transcribe: binding("transcribe", "ctrl+space"),
  pause: binding("pause", "f6"),
  show_history: binding("show_history", ""),
  copy_latest_history: binding("copy_latest_history", ""),
  transcribe_with_post_process: binding(
    "transcribe_with_post_process",
    "ctrl+shift+space",
  ),
  cancel: binding("cancel", "escape"),
};

/** Replaces the desktop side of the app with fixed, fake answers. */
export const mockTauri = (page: Page, options: TauriMockOptions = {}) =>
  page.addInitScript(
    ({ settings, answers, failures, platform, bindings }) => {
      let nextId = 0;
      const callbacks = new Map<number, (payload: unknown) => unknown>();
      const listeners = new Map<number, { event: string; handler: number }>();
      const appSettings: Record<string, unknown> = {
        onboarding_completed: true,
        app_language: "en",
        show_whats_new_on_update: false,
        update_checks_enabled: false,
        keyboard_implementation: "tauri",
        shortcut_activation: "toggle",
        sound_theme: "marimba",
        audio_feedback: true,
        audio_feedback_volume: 0.5,
        microphone_priority: [],
        bindings,
        ...settings,
      };
      const microphones = {
        revision: 1,
        devices: [],
        unavailable: [],
        active: null,
        next: null,
        is_recording: false,
        error: null,
      };
      const mock: Window["tauriMock"] = {
        calls: [],
        failures: failures ?? {},
        answers: {
          get_app_settings: appSettings,
          get_default_settings: appSettings,
          get_history_entries: { entries: [], has_more: false },
          get_microphone_status: microphones,
          refresh_microphone_devices: microphones,
          get_available_models: [],
          get_available_microphones: [],
          get_available_output_devices: [],
          get_current_model: "",
          check_custom_sounds: { start: false, stop: false },
          "plugin:app|identifier": "com.phonara.test",
          "plugin:app|version": "0.0.0",
          "plugin:os|locale": "en-US",
          "plugin:dialog|message": "Yes",
          ...answers,
        },
        emit: (event, payload) => {
          for (const [id, listener] of listeners) {
            if (listener.event !== event) continue;
            callbacks.get(listener.handler)?.({ event, id, payload });
          }
        },
      };
      window.tauriMock = mock;
      Reflect.set(window, "__TAURI_OS_PLUGIN_INTERNALS__", {
        platform,
        os_type: platform,
        family: "unix",
        version: "test",
        arch: "x86_64",
        exe_extension: "",
        eol: "\n",
      });
      Reflect.set(window, "__TAURI_EVENT_PLUGIN_INTERNALS__", {
        unregisterListener: (_event: string, id: number) =>
          listeners.delete(id),
      });
      Reflect.set(window, "__TAURI_INTERNALS__", {
        metadata: {
          currentWindow: { label: "main" },
          currentWebview: { label: "main", windowLabel: "main" },
        },
        convertFileSrc: (path: string) => path,
        invoke: async (command: string, args: Record<string, unknown> = {}) => {
          if (command === "plugin:event|listen") {
            const id = nextId++;
            listeners.set(id, {
              event: args.event as string,
              handler: args.handler as number,
            });
            return id;
          }
          if (command === "plugin:event|unlisten") {
            listeners.delete(args.eventId as number);
            return null;
          }
          mock.calls.push({ command, args });
          if (command in mock.failures) throw mock.failures[command];
          return mock.answers[command] ?? null;
        },
        transformCallback: (callback: (payload: unknown) => unknown) => {
          const id = nextId++;
          callbacks.set(id, callback);
          return id;
        },
        unregisterCallback: (id: number) => callbacks.delete(id),
        runCallback: (id: number, payload: unknown) =>
          callbacks.get(id)?.(payload),
      });
    },
    {
      settings: options.settings,
      answers: options.answers,
      failures: options.failures,
      platform: options.platform ?? "linux",
      bindings: BINDINGS,
    },
  );

export const callsTo = (page: Page, command: string): Promise<TauriCall[]> =>
  page.evaluate(
    (name) => window.tauriMock.calls.filter((call) => call.command === name),
    command,
  );
