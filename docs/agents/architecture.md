# Architecture

## Backend (`src-tauri/src/`)

- `lib.rs`: entry point, Tauri setup, manager initialization. `main.rs`
  parses the CLI.
- `managers/`: core logic, initialized at startup and held in Tauri state.
  - `audio.rs` (+ `audio/`): recording and device management
  - `model.rs` (+ `model/download/`): model download and management;
    `gguf_meta.rs`, `model_capabilities.rs`
  - `transcription.rs`: speech-to-text pipeline
  - `history.rs`: transcription history storage
- `engine_supervisor/`: the C++ inference engine (transcribe-cpp) runs in a
  supervised worker process (`supervisor.rs`, `worker.rs`, `protocol.rs`).
- `transcription_coordinator.rs`: shortcut input state machine (debounce,
  release grace, hold-or-toggle).
- `audio_toolkit/`: low-level audio: `audio/` (device enumeration, recording,
  resampling, wireless checks), `vad/` (Earshot and Silero, smoothed),
  `text.rs`, `lang_id.rs`.
- `commands/`: Tauri command handlers (audio, history, models, openai,
  transcription).
- `shortcut/`: global shortcuts (`mod.rs`, `handler.rs`, `phonara_keys.rs`,
  `tauri_impl.rs`, `setting_commands.rs`).
- `clipboard.rs`, `paste_tx/` (per-OS paste transactions), `input.rs`:
  text output.
- `settings.rs`: persisted settings (tauri-plugin-store).
- `overlay.rs`: recording overlay window (platform-specific).
- `cli.rs`, `signal_handle.rs` (`send_transcription_input()`, shared by signal
  handlers and the CLI), `utils.rs` (platform helpers).
- `llm_client.rs`, `local_llm_cli.rs`, `apple_intelligence.rs`:
  post-processing providers. `catalog/`: bundled model catalog
  (`scripts/gen_catalog.py` generates `catalog.json`).
- `vendor/`: patched Tauri plugins (opener, single-instance); provenance in
  `src-tauri/vendor/README.md`.

## Frontend (`src/`)

- `App.tsx`: main component with the onboarding flow.
- `components/`: `settings/`, `model-selector/`, `onboarding/`,
  `update-checker/`, `whats-new/`, shared `shared/`, `ui/`, `icons/`, `footer/`.
- `overlay/`: recording overlay window entry and UI.
- `stores/`: Zustand stores (`settingsStore.ts`, `modelStore.ts`,
  `microphoneStore.ts`, ...). `hooks/useSettings.ts` exposes settings.
- `bindings.ts`: generated tauri-specta bindings.
- `lib/types/`: shared types. Path alias `@/` maps to `./src/`.
- `i18n/`: `index.ts`, `languages.ts`, `locales/<lang>/translation.json`
  (English is the source). ESLint rejects hardcoded JSX strings.

## Patterns

- Command-event: frontend to backend through Tauri commands, backend to
  frontend through events.
- Pipeline: audio, VAD, Whisper-family (transcribe-cpp, GGML/GGUF) or ONNX
  engines (transcribe-rs: Parakeet, Moonshine, SenseVoice, ...), text output
  to clipboard/paste.
- State: Zustand, Tauri command, Rust state, persistence via the store plugin.
- Main libraries: `handy-cpal` (audio I/O), `vad-rs`, `handy-keys` and Tauri
  global shortcuts, `rubato` (resampling), `rodio` (feedback sounds).

## Application flow

1. Starts minimized to the tray, loads settings, initializes managers.
2. First run downloads a preferred model.
3. A global shortcut (toggle or push-to-talk) starts recording with VAD.
4. Audio is transcribed; text is pasted into the active application.

Settings cover shortcuts, microphone priority list and output device, model
preferences, audio feedback, translation and post-processing.

## Single instance and CLI

Launching a second instance brings the settings window to front. Remote flags
are sent to the running instance through `tauri_plugin_single_instance`, then
the second process exits. Flags are runtime-only and never persisted.
Definitions: `cli.rs`; parsing `main.rs`; application `lib.rs`; shared logic
`signal_handle.rs`.

| Flag                                                                                                             | Effect                                |
| ---------------------------------------------------------------------------------------------------------------- | ------------------------------------- |
| `--toggle-transcription`, `--toggle-post-process`, `--cancel`                                                    | Control a running instance            |
| `--start-hidden`, `--no-tray`                                                                                    | Start without window / without tray   |
| `--debug`                                                                                                        | Trace logging                         |
| `--transcribe`, `-f/--transcribe-file <WAV>`, `--model`, `--device-index`, `--repeat`, `--json`, `--auto-submit` | Headless transcription options        |
| `--list-devices`, `--list-models`, `--audio-diagnostics`, `--probe-microphone <ID>`                              | Diagnostics without recording to disk |

Debug UI: `Cmd+Shift+D` (macOS) or `Ctrl+Shift+D` (Windows/Linux).

## Platform notes

- macOS: Metal acceleration; accessibility permission required for shortcuts.
- Windows x86_64: Vulkan with dynamic CPU backends; Windows ARM: static
  CPU-only transcribe-cpp; NSIS installers are
  code-signed only when the Azure signing secrets are configured.
- Linux: OpenBLAS + Vulkan, limited Wayland support; overlay disabled by default and uses
  GTK layer shell (disable with `PHONARA_NO_GTK_LAYER_SHELL=1`, legacy
  `HANDY_NO_GTK_LAYER_SHELL`).
- Nix: the package sets `PHONARA_DISABLE_UPDATER=1` (alias
  `HANDY_DISABLE_UPDATER`) to disable the self-updater at runtime without
  changing persisted settings, since `/nix/store` is immutable.

## Code style

- Rust: descriptive names, doc comments on public APIs, explicit errors.
- React: functional components with hooks, small focused components,
  Tailwind CSS for styling.
