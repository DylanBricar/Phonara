# Known debt

## Oversized authored files (> 400 lines, checker `--sizes`, December 2026)

Split the part you change when touching one of these. `src/bindings.ts`
(714) is generated and exempt.

| Lines | File                                                                 |
| ----: | -------------------------------------------------------------------- |
|  3261 | `src-tauri/src/managers/model.rs`                                    |
|  2532 | `src-tauri/src/managers/transcription.rs`                            |
|  2436 | `src-tauri/src/settings.rs`                                          |
|  2067 | `src-tauri/src/engine_supervisor/supervisor.rs`                      |
|  1946 | `src-tauri/src/transcription_coordinator.rs`                         |
|  1932 | `src-tauri/src/shortcut/mod.rs`                                      |
|  1560 | `src-tauri/src/clipboard.rs`                                         |
|  1543 | `src-tauri/src/actions.rs`                                           |
|  1378 | `src-tauri/src/lib.rs`                                               |
|  1290 | `src-tauri/src/managers/history.rs`                                  |
|  1008 | `src-tauri/src/overlay.rs`                                           |
|  1003 | `src-tauri/src/local_llm_cli.rs`                                     |
|   966 | `src-tauri/src/managers/audio.rs`                                    |
|   905 | `src-tauri/src/audio_toolkit/text.rs`                                |
|   789 | `src-tauri/src/llm_client.rs`                                        |
|   759 | `src-tauri/src/tray.rs`                                              |
|   738 | `src-tauri/src/secure_input.rs`                                      |
|   720 | `src-tauri/src/paste_tx/windows.rs`                                  |
|   712 | `tests/microphones.spec.ts`                                          |
|   613 | `src/stores/settingsStore.ts`                                        |
|   604 | `src-tauri/build.rs`                                                 |
|   591 | `src-tauri/src/paste_tx/mod.rs`                                      |
|   582 | `src-tauri/src/microphone.rs`                                        |
|   579 | `src-tauri/src/managers/model/download/tests.rs`                     |
|   568 | `src-tauri/src/shortcut/phonara_keys.rs`                             |
|   565 | `tests/unit/settingsStoreIntegration.test.ts`                        |
|   522 | `src-tauri/src/commands/audio.rs`                                    |
|   502 | `src/overlay/RecordingOverlay.css`                                   |
|   494 | `src-tauri/src/managers/gguf_meta.rs`                                |
|   486 | `src/components/settings/history/HistorySettings.tsx`                |
|   486 | `src-tauri/src/engine_supervisor/worker.rs`                          |
|   485 | `src-tauri/src/audio_toolkit/audio/recorder.rs`                      |
|   478 | `src/components/settings/post-processing/PostProcessingSettings.tsx` |
|   472 | `tests/unit/postProcessModels.test.ts`                               |
|   462 | `src-tauri/src/audio_toolkit/audio/wireless/windows.rs`              |
|   445 | `src-tauri/src/audio_toolkit/audio/wireless/policy.rs`               |
|   433 | `src/overlay/RecordingOverlay.tsx`                                   |
|   432 | `src-tauri/src/input.rs`                                             |
|   428 | `src-tauri/src/audio_toolkit/audio/recorder/tests.rs`                |
|   419 | `src/components/onboarding/AccessibilityOnboarding.tsx`              |
|   417 | `src-tauri/src/catalog/mod.rs`                                       |
|   412 | `src/stores/modelStore.ts`                                           |
|   405 | `src-tauri/src/managers/audio/microphones.rs`                        |

## Areas without automated tests

- Many React components under `src/components/` (Playwright covers the app
  shell, settings journeys with a fake desktop, audio player and microphones).
- Platform paste paths (`paste_tx/macos.rs`, `paste_tx/windows.rs`), tray,
  overlay window and GTK layer shell: validated by manual/GUI checks only.
- Nix modules (`nix/`) beyond the `nix-check` build.

## Delete candidates (not removed)

- Dated investigation records not linked from any doc:
  `docs/recording-startup-2026-10-22.md`,
  `docs/verification-0.9.7-2026-10-21.md`; also
  `docs/verification-2026-10-21.md` and `docs/security-review-2026-10-21.md`
  (linked only from other dated records). Kept as evidence; archive once
  superseded.
- `scripts/mirror_models.py`: maintainer-only R2 mirroring tool, not
  referenced by CI or docs.

## Unused backend surface

- Settings `gemini_api_key`, `gemini_model`, `openai_api_key`, `openai_model`
  and their commands and store updaters have no screen since cloud
  transcription left. Remove them with a settings migration.
- `post_process_actions` (numbered prompts) has commands and state, no screen.
- Commands without a caller: `getAvailableTypingTools`,
  `getClamshellMicrophone`, `getMicrophoneMode`, `getModelInfo`,
  `getSelectedChannel`, `getSelectedMicrophone`, `getSelectedOutputDevice`,
  `isModelLoading`, `triggerUpdateCheck`.

## Known limits

- About 150 strings added since the fork are still English in 22 of the 24
  locales (French and English are complete). `check:translations` only checks
  that keys exist.
- API keys are stored unencrypted in `settings_store.json`; moving them to the
  system keychain needs a migration and an owner decision.
- `wtype`, `ydotool`, `kwtype` and `xdotool` receive the dictated text as a
  process argument, visible to other processes of the same machine.
- `lib.rs` stops at startup without a window when a manager cannot start, for
  example on an unreadable history database.
- A press made while a cancelled batch transcription finishes is ignored.
- Long WAV files are decoded whole in memory (issue #11).
- No free-space check before a model download; a full disk is reported when it
  happens and the partial file is kept for resuming.
- The portable Windows installer can be pointed at a normal installation.
- `latest.json` has no deb, rpm or msi entry: those packages do not self-update.
- `THIRD-PARTY-NOTICES.md` lists the main bundled components by hand, not every
  Rust crate and npm package.
- Copied files are not put back on the clipboard after a paste on Windows and
  Linux, except with the Windows "Reliable paste" option. Text and images are.
- A model whose hash check is interrupted by quitting the app counts as
  installed at the next start.
- Switching to the Tauri shortcut backend while macOS Secure Input is active and
  another reconcile runs can leave shortcuts off until the next restart.
