# Known debt

## Oversized authored files (> 400 lines, checker `--sizes`, December 2026)

Split the part you change when touching one of these. `src/bindings.ts`
(714) is generated and exempt.

| Lines | File                                                                 |
| ----: | -------------------------------------------------------------------- |
|  3307 | `src-tauri/src/managers/model.rs`                                    |
|  2512 | `src-tauri/src/managers/transcription.rs`                            |
|  2352 | `src-tauri/src/settings.rs`                                          |
|  2067 | `src-tauri/src/engine_supervisor/supervisor.rs`                      |
|  1946 | `src-tauri/src/transcription_coordinator.rs`                         |
|  1792 | `src-tauri/src/shortcut/mod.rs`                                      |
|  1687 | `src-tauri/src/actions.rs`                                           |
|  1603 | `src-tauri/src/clipboard.rs`                                         |
|  1373 | `src-tauri/src/lib.rs`                                               |
|  1279 | `src-tauri/src/managers/history.rs`                                  |
|  1003 | `src-tauri/src/local_llm_cli.rs`                                     |
|   997 | `src-tauri/src/overlay.rs`                                           |
|   938 | `src-tauri/src/managers/audio.rs`                                    |
|   905 | `src-tauri/src/audio_toolkit/text.rs`                                |
|   789 | `src-tauri/src/llm_client.rs`                                        |
|   759 | `src-tauri/src/tray.rs`                                              |
|   717 | `src-tauri/src/secure_input.rs`                                      |
|   712 | `tests/microphones.spec.ts`                                          |
|   701 | `src-tauri/src/paste_tx/windows.rs`                                  |
|   610 | `src/components/settings/post-processing/PostProcessingSettings.tsx` |
|   604 | `src-tauri/build.rs`                                                 |
|   600 | `src-tauri/src/shortcut/phonara_keys.rs`                             |
|   591 | `src-tauri/src/paste_tx/mod.rs`                                      |
|   582 | `src-tauri/src/microphone.rs`                                        |
|   579 | `src-tauri/src/managers/model/download/tests.rs`                     |
|   557 | `src/stores/settingsStore.ts`                                        |
|   524 | `tests/unit/settingsStoreIntegration.test.ts`                        |
|   522 | `src-tauri/src/commands/audio.rs`                                    |
|   502 | `src/overlay/RecordingOverlay.css`                                   |
|   494 | `src-tauri/src/managers/gguf_meta.rs`                                |
|   486 | `src-tauri/src/audio_toolkit/audio/recorder.rs`                      |
|   486 | `src-tauri/src/engine_supervisor/worker.rs`                          |
|   472 | `tests/unit/postProcessModels.test.ts`                               |
|   462 | `src-tauri/src/audio_toolkit/audio/wireless/windows.rs`              |
|   458 | `src/components/settings/history/HistorySettings.tsx`                |
|   445 | `src-tauri/src/audio_toolkit/audio/wireless/policy.rs`               |
|   429 | `src/overlay/RecordingOverlay.tsx`                                   |
|   428 | `src-tauri/src/audio_toolkit/audio/recorder/tests.rs`                |
|   419 | `src/components/onboarding/AccessibilityOnboarding.tsx`              |
|   417 | `src-tauri/src/catalog/mod.rs`                                       |
|   412 | `src/stores/modelStore.ts`                                           |
|   405 | `src-tauri/src/managers/audio/microphones.rs`                        |

## Areas without automated tests

- Most React components under `src/components/` (unit tests cover stores,
  formatting, keyboard, onboarding download state and overlay presentation;
  Playwright covers app shell, audio player and microphones).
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
