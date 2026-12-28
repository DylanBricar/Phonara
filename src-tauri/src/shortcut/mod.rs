//! Keyboard shortcut management module
//!
//! This module provides a unified interface for keyboard shortcuts with
//! multiple backend implementations:
//!
//! - `tauri`: Uses Tauri's built-in global-shortcut plugin
//! - `phonara_keys`: Uses the handy-keys library for more control
//!
//! The active implementation is determined by the `keyboard_implementation`
//! setting and can be changed at runtime.

mod handler;
pub mod phonara_keys;
pub mod setting_commands;
pub mod tauri_impl;

use log::{debug, error, info, warn};
use serde::Serialize;
use specta::Type;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(any(target_os = "windows", target_os = "macos"))]
use crate::settings::ThemeMode;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use crate::settings::APPLE_INTELLIGENCE_DEFAULT_MODEL_ID;
use crate::settings::{
    self, get_settings, is_cli_post_process_provider, AutoSubmitKey, ClipboardHandling,
    KeyboardImplementation, LLMPrompt, OverlayPosition, OverlayStyle, PasteMethod,
    ShortcutActivation, ShortcutBinding, SoundTheme, TypingTool, VadBackend,
    APPLE_INTELLIGENCE_PROVIDER_ID,
};
use crate::tray;

// Note: Commands are accessed via shortcut::phonara_keys:: in lib.rs

/// Initialize shortcuts using the configured implementation
pub fn init_shortcuts(app: &AppHandle) {
    let user_settings = settings::load_or_create_app_settings(app);

    // Check which implementation to use
    match user_settings.keyboard_implementation {
        KeyboardImplementation::Tauri => {
            tauri_impl::init_shortcuts(app);
        }
        KeyboardImplementation::PhonaraKeys => {
            if let Err(e) = phonara_keys::init_shortcuts(app) {
                error!("Failed to initialize phonara-keys shortcuts: {}", e);
                // Fall back to Tauri implementation and persist this fallback
                warn!("Falling back to Tauri global shortcut implementation and saving fallback to settings");

                // Update settings to persist the fallback so we don't retry PhonaraKeys on next launch
                settings::update_settings(app, |settings| {
                    settings.keyboard_implementation = KeyboardImplementation::Tauri;
                });

                tauri_impl::init_shortcuts(app);
            }
        }
    }
}

static CANCEL_REQUESTED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, PartialEq, Eq)]
#[cfg(not(target_os = "linux"))]
struct CancelRegistration {
    implementation: KeyboardImplementation,
    binding: String,
}

#[cfg(not(target_os = "linux"))]
static CANCEL_REGISTERED: std::sync::Mutex<Option<CancelRegistration>> =
    std::sync::Mutex::new(None);

/// Reconcile the actual registration with the latest desired state. Restore the
/// previous registration if replacing it fails, preserving a working cancel key.
#[cfg(any(not(target_os = "linux"), test))]
fn reconcile_registration<T: Clone + PartialEq>(
    registered: &mut Option<T>,
    desired: Option<T>,
    mut unregister: impl FnMut(&T) -> Result<(), String>,
    mut register: impl FnMut(&T) -> Result<(), String>,
) -> Result<(), String> {
    if *registered == desired {
        return Ok(());
    }
    let previous = registered.clone();
    if let Some(previous) = previous.as_ref() {
        unregister(previous)?;
        *registered = None;
    }
    if let Some(next) = desired {
        if let Err(error) = register(&next) {
            if let Some(previous) = previous {
                if let Err(restore_error) = register(&previous) {
                    return Err(format!(
                        "{error}; restoring the previous cancel shortcut also failed: {restore_error}"
                    ));
                }
                *registered = Some(previous);
            }
            return Err(error);
        }
        *registered = Some(next);
    }
    Ok(())
}

/// Register the cancel shortcut (called when recording starts)
pub fn register_cancel_shortcut(app: &AppHandle) {
    // A confirmed cancel latches CANCEL_SUPPRESSED to true to absorb Escape spam;
    // clear it (and any stale double-press confirmation) at each new recording so
    // cancel works again for this recording.
    handler::reset_cancel_suppression();
    handler::reset_cancel_confirmation();
    // Track recording lifecycle independently of the current implementation so
    // switching implementations mid-recording cannot leave stale fallback state.
    crate::secure_input::register_cancel_fallback(app);
    CANCEL_REQUESTED.store(true, Ordering::SeqCst);
    schedule_cancel_reconcile(app);
}

/// Unregister the cancel shortcut (called when recording stops)
pub fn unregister_cancel_shortcut(app: &AppHandle) {
    crate::secure_input::unregister_cancel_fallback(app);

    CANCEL_REQUESTED.store(false, Ordering::SeqCst);
    schedule_cancel_reconcile(app);
}

fn schedule_cancel_reconcile(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    let _ = app;

    #[cfg(not(target_os = "linux"))]
    {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let mut registered = CANCEL_REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
            let settings = get_settings(&app);
            let desired = if CANCEL_REQUESTED.load(Ordering::SeqCst) {
                settings
                    .bindings
                    .get("cancel")
                    .map(|binding| CancelRegistration {
                        implementation: settings.keyboard_implementation,
                        binding: binding.current_binding.clone(),
                    })
            } else {
                None
            };
            let apply = |registration: &CancelRegistration, enable: bool| {
                let binding = ShortcutBinding {
                    id: "cancel".to_string(),
                    name: String::new(),
                    description: String::new(),
                    default_binding: String::new(),
                    current_binding: registration.binding.clone(),
                };
                match (registration.implementation, enable) {
                    (KeyboardImplementation::Tauri, true) => {
                        tauri_impl::register_shortcut(&app, binding)
                    }
                    (KeyboardImplementation::Tauri, false) => {
                        tauri_impl::unregister_shortcut(&app, binding)
                    }
                    (KeyboardImplementation::PhonaraKeys, true) => {
                        phonara_keys::register_shortcut(&app, binding)
                    }
                    (KeyboardImplementation::PhonaraKeys, false) => {
                        phonara_keys::unregister_shortcut(&app, binding)
                    }
                }
            };
            if let Err(error) = reconcile_registration(
                &mut registered,
                desired,
                |registration| apply(registration, false),
                |registration| apply(registration, true),
            ) {
                error!("Failed to reconcile cancel shortcut: {}", error);
            }
        });
    }
}

/// Register a shortcut using the appropriate implementation
pub fn register_shortcut(app: &AppHandle, binding: ShortcutBinding) -> Result<(), String> {
    let settings = get_settings(app);
    match settings.keyboard_implementation {
        KeyboardImplementation::Tauri => tauri_impl::register_shortcut(app, binding),
        KeyboardImplementation::PhonaraKeys => phonara_keys::register_shortcut(app, binding),
    }
}

/// Unregister a shortcut using the appropriate implementation
pub fn unregister_shortcut(app: &AppHandle, binding: ShortcutBinding) -> Result<(), String> {
    let settings = get_settings(app);
    match settings.keyboard_implementation {
        KeyboardImplementation::Tauri => tauri_impl::unregister_shortcut(app, binding),
        KeyboardImplementation::PhonaraKeys => phonara_keys::unregister_shortcut(app, binding),
    }
}

// ============================================================================
// Binding Management Commands
// ============================================================================

#[derive(Serialize, Type)]
pub struct BindingResponse {
    success: bool,
    binding: Option<ShortcutBinding>,
    error: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub fn change_binding(
    app: AppHandle,
    id: String,
    binding: String,
) -> Result<BindingResponse, String> {
    // Reject empty bindings — every shortcut should have a value
    if binding.trim().is_empty() {
        return Err("Binding cannot be empty".to_string());
    }

    let settings = settings::get_settings(&app);

    // Get the binding to modify, or create it from defaults if it doesn't exist
    let binding_to_modify = match settings.bindings.get(&id) {
        Some(binding) => binding.clone(),
        None => {
            // Try to get the default binding for this id
            let default_settings = settings::get_default_settings();
            match default_settings.bindings.get(&id) {
                Some(default_binding) => {
                    warn!(
                        "Binding '{}' not found in settings, creating from defaults",
                        id
                    );
                    default_binding.clone()
                }
                None => {
                    let error_msg = format!("Binding with id '{}' not found in defaults", id);
                    warn!("change_binding error: {}", error_msg);
                    return Ok(BindingResponse {
                        success: false,
                        binding: None,
                        error: Some(error_msg),
                    });
                }
            }
        }
    };

    if let Some(other) = conflicting_binding(&settings, &id, &binding) {
        warn!("change_binding: '{}' is already used by '{}'", id, other);
        return Err(SHORTCUT_IN_USE_ERROR.to_string());
    }

    // If this is the cancel binding, just update the settings and return
    // It's managed dynamically, so we don't register/unregister here
    if id == "cancel" {
        validate_shortcut_for_implementation(&binding, settings.keyboard_implementation)?;
        let mut updated_binding = binding_to_modify;
        updated_binding.current_binding = binding;
        settings::update_settings(&app, |settings| {
            settings.bindings.insert(id, updated_binding.clone());
        });
        crate::secure_input::reconcile_fallback(&app);
        schedule_cancel_reconcile(&app);
        return Ok(BindingResponse {
            success: true,
            binding: Some(updated_binding),
            error: None,
        });
    }

    // Unregister the existing binding
    if let Err(e) = unregister_shortcut(&app, binding_to_modify.clone()) {
        let error_msg = format!("Failed to unregister shortcut: {}", e);
        error!("change_binding error: {}", error_msg);
    }

    // Validate the new shortcut for the current keyboard implementation
    if let Err(e) = validate_shortcut_for_implementation(&binding, settings.keyboard_implementation)
    {
        warn!("change_binding validation error: {}", e);
        restore_registration(&app, &binding_to_modify);
        return Err(e);
    }

    // Create an updated binding
    let mut updated_binding = binding_to_modify.clone();
    updated_binding.current_binding = binding;

    // Register the new binding
    if let Err(e) = register_shortcut(&app, updated_binding.clone()) {
        let error_msg = format!("Failed to register shortcut: {}", e);
        error!("change_binding error: {}", error_msg);
        restore_registration(&app, &binding_to_modify);
        return Ok(BindingResponse {
            success: false,
            binding: None,
            error: Some(error_msg),
        });
    }

    // Update the binding in the settings
    settings::update_settings(&app, |settings| {
        settings.bindings.insert(id, updated_binding.clone());
    });
    crate::secure_input::reconcile_fallback(&app);

    // Return the updated binding
    Ok(BindingResponse {
        success: true,
        binding: Some(updated_binding),
        error: None,
    })
}

/// Marker the frontend maps to a localized message.
const SHORTCUT_IN_USE_ERROR: &str = "shortcut-in-use";

/// The other active binding that already uses `shortcut`, if any. Both
/// registrations would "succeed" on some backends while only one ever fires.
fn conflicting_binding(
    settings: &settings::AppSettings,
    id: &str,
    shortcut: &str,
) -> Option<String> {
    settings
        .bindings
        .iter()
        .filter(|(other_id, _)| {
            other_id.as_str() != id
                && (other_id.as_str() != "transcribe_with_post_process"
                    || settings.post_process_enabled)
        })
        .find(|(_, other)| {
            is_same_shortcut(
                settings.keyboard_implementation,
                &other.current_binding,
                shortcut,
            )
        })
        .map(|(other_id, _)| other_id.clone())
}

fn is_same_shortcut(implementation: KeyboardImplementation, a: &str, b: &str) -> bool {
    fn parsed_equal<T: std::str::FromStr + PartialEq>(a: &str, b: &str) -> bool {
        matches!((a.parse::<T>(), b.parse::<T>()), (Ok(a), Ok(b)) if a == b)
    }
    match implementation {
        KeyboardImplementation::Tauri => {
            parsed_equal::<tauri_plugin_global_shortcut::Shortcut>(a, b)
        }
        KeyboardImplementation::PhonaraKeys => parsed_equal::<handy_keys::Hotkey>(a, b),
    }
}

/// Best-effort re-register of the previous binding after a failed change,
/// so a failure leaves the user's shortcut working exactly as before.
fn restore_registration(app: &AppHandle, binding: &ShortcutBinding) {
    if let Err(e) = register_shortcut(app, binding.clone()) {
        error!(
            "Failed to restore previous binding '{}' ({}): {}",
            binding.id, binding.current_binding, e
        );
    }
}

#[tauri::command]
#[specta::specta]
pub fn reset_binding(app: AppHandle, id: String) -> Result<BindingResponse, String> {
    let binding = settings::get_stored_binding(&app, &id)
        .ok_or_else(|| format!("Binding '{}' not found", id))?;
    if binding.default_binding.trim().is_empty() {
        return Ok(clear_binding(&app, binding));
    }
    change_binding(app, id, binding.default_binding)
}

/// Some optional shortcuts have no default: resetting them removes the shortcut.
fn clear_binding(app: &AppHandle, mut binding: ShortcutBinding) -> BindingResponse {
    if !binding.current_binding.trim().is_empty() {
        if let Err(e) = unregister_shortcut(app, binding.clone()) {
            warn!("Failed to unregister '{}': {}", binding.id, e);
        }
        binding.current_binding.clear();
        settings::update_settings(app, |settings| {
            settings
                .bindings
                .insert(binding.id.clone(), binding.clone());
        });
        crate::secure_input::reconcile_fallback(app);
    }
    BindingResponse {
        success: true,
        binding: Some(binding),
        error: None,
    }
}

/// Unregister every binding while the user is recording a new shortcut in
/// the UI, so no existing shortcut can fire — or swallow the keystrokes —
/// mid-capture. The "cancel" binding is untouched: it is managed dynamically
/// by the recording lifecycle.
pub fn suspend_all_shortcuts(app: &AppHandle) {
    for (id, binding) in settings::get_bindings(app) {
        if id == "cancel" {
            continue;
        }
        if let Err(e) = unregister_shortcut(app, binding) {
            debug!(
                "suspend_all_shortcuts: could not unregister '{}': {}",
                id, e
            );
        }
    }
}

/// Re-register every binding from settings after shortcut recording ends.
/// Registering an already-registered shortcut fails cleanly in both
/// implementations, so this is idempotent and safe on every exit path.
pub fn resume_all_shortcuts(app: &AppHandle) {
    let settings = get_settings(app);
    for (id, binding) in &settings.bindings {
        if id == "cancel" {
            continue;
        }
        if id == "transcribe_with_post_process" && !settings.post_process_enabled {
            continue;
        }
        if let Err(e) = register_shortcut(app, binding.clone()) {
            debug!("resume_all_shortcuts: could not register '{}': {}", id, e);
        }
    }
}

/// Temporarily unregister all bindings while the user is recording a
/// shortcut in the UI. This avoids firing actions while keys are recorded.
#[tauri::command]
#[specta::specta]
pub fn suspend_all_bindings(app: AppHandle) -> Result<(), String> {
    suspend_all_shortcuts(&app);
    Ok(())
}

/// Re-register all bindings after the user has finished recording.
#[tauri::command]
#[specta::specta]
pub fn resume_all_bindings(app: AppHandle) -> Result<(), String> {
    resume_all_shortcuts(&app);
    Ok(())
}

// ============================================================================
// Keyboard Implementation Switching
// ============================================================================

/// Result of changing keyboard implementation
#[derive(Serialize, Type)]
pub struct ImplementationChangeResult {
    pub success: bool,
    /// List of binding IDs that were reset to defaults due to incompatibility
    pub reset_bindings: Vec<String>,
}

/// Change the keyboard implementation with runtime switching.
/// This will unregister all shortcuts from the old implementation,
/// validate shortcuts for the new implementation (resetting invalid ones to defaults),
/// and register them with the new implementation.
#[tauri::command]
#[specta::specta]
pub fn change_keyboard_implementation_setting(
    app: AppHandle,
    implementation: String,
) -> Result<ImplementationChangeResult, String> {
    let current_settings = settings::get_settings(&app);
    let current_impl = current_settings.keyboard_implementation;
    let new_impl = parse_keyboard_implementation(&implementation);

    // If same implementation, nothing to do
    if current_impl == new_impl {
        return Ok(ImplementationChangeResult {
            success: true,
            reset_bindings: vec![],
        });
    }

    info!(
        "Switching keyboard implementation from {:?} to {:?}",
        current_impl, new_impl
    );

    // Unregister all shortcuts from the current implementation
    unregister_all_shortcuts(&app, current_impl);

    // Update the setting
    settings::update_settings(&app, |settings| {
        settings.keyboard_implementation = new_impl;
    });

    let reset_bindings = activate_implementation(&app, new_impl)?;

    // Emit event to notify frontend of the change
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "keyboard_implementation",
            "value": implementation,
            "reset_bindings": reset_bindings
        }),
    );

    info!("Keyboard implementation switched to {:?}", new_impl);

    Ok(ImplementationChangeResult {
        success: true,
        reset_bindings,
    })
}

/// Unregister the current shortcuts, let `replace` swap the stored settings,
/// then register whatever the new settings ask for.
pub fn replace_settings_and_shortcuts(app: &AppHandle, replace: impl FnOnce()) {
    if app
        .try_state::<crate::commands::ShortcutsInitialized>()
        .is_none()
    {
        replace();
        return;
    }
    unregister_all_shortcuts(app, get_settings(app).keyboard_implementation);
    replace();
    if let Err(e) = activate_implementation(app, get_settings(app).keyboard_implementation) {
        error!("Failed to register the imported shortcuts: {}", e);
    }
}

/// Register the stored shortcuts with `new_impl` and return the ids of the
/// bindings that had to be reset because it cannot express them.
fn activate_implementation(
    app: &AppHandle,
    new_impl: KeyboardImplementation,
) -> Result<Vec<String>, String> {
    // Carbon fallback registrations use the Tauri plugin. Remove them before
    // registering the full Tauri implementation to avoid duplicate conflicts.
    if new_impl == KeyboardImplementation::Tauri {
        crate::secure_input::reconcile_fallback(app);
    }

    // Initialize new implementation if needed (PhonaraKeys needs state).
    if new_impl == KeyboardImplementation::PhonaraKeys
        && initialize_phonara_keys_with_rollback(app)?
    {
        // Shortcuts already registered during init.
        crate::secure_input::reconcile_fallback(app);
        schedule_cancel_reconcile(app);
        return Ok(Vec::new());
    }

    // Register all shortcuts with new implementation, resetting invalid ones
    let reset_bindings = register_all_shortcuts_for_implementation(app, new_impl);
    crate::secure_input::reconcile_fallback(app);
    schedule_cancel_reconcile(app);

    Ok(reset_bindings)
}

// ============================================================================
// Validation Helpers
// ============================================================================

/// Validate a shortcut for a specific implementation
fn validate_shortcut_for_implementation(
    raw: &str,
    implementation: KeyboardImplementation,
) -> Result<(), String> {
    match implementation {
        KeyboardImplementation::Tauri => tauri_impl::validate_shortcut(raw),
        KeyboardImplementation::PhonaraKeys => phonara_keys::validate_shortcut(raw),
    }
}

/// Parse a keyboard implementation string into the enum
fn parse_keyboard_implementation(s: &str) -> KeyboardImplementation {
    match s {
        "tauri" => KeyboardImplementation::Tauri,
        "handy_keys" | "phonara_keys" => KeyboardImplementation::PhonaraKeys,
        other => {
            warn!(
                "Invalid keyboard implementation '{}', defaulting to tauri",
                other
            );
            KeyboardImplementation::Tauri
        }
    }
}

/// Unregister all shortcuts for the current implementation
fn unregister_all_shortcuts(app: &AppHandle, implementation: KeyboardImplementation) {
    let bindings = settings::get_bindings(app);

    for (id, binding) in bindings {
        // Skip cancel shortcut as it's dynamically registered
        if id == "cancel" {
            continue;
        }

        let result = match implementation {
            KeyboardImplementation::Tauri => tauri_impl::unregister_shortcut(app, binding),
            KeyboardImplementation::PhonaraKeys => phonara_keys::unregister_shortcut(app, binding),
        };

        if let Err(e) = result {
            warn!(
                "Failed to unregister shortcut '{}' during switch: {}",
                id, e
            );
        }
    }
}

/// Register all shortcuts for a specific implementation, validating and resetting invalid ones
fn register_all_shortcuts_for_implementation(
    app: &AppHandle,
    implementation: KeyboardImplementation,
) -> Vec<String> {
    let mut reset_bindings = Vec::new();
    let mut reset_updates = Vec::new();
    let default_bindings = settings::get_default_settings().bindings;
    let current_settings = settings::get_settings(app);

    for (id, default_binding) in &default_bindings {
        // Skip cancel shortcut as it's dynamically registered
        if id == "cancel" {
            continue;
        }

        // Skip post-processing shortcut when the feature is disabled
        if id == "transcribe_with_post_process" && !current_settings.post_process_enabled {
            continue;
        }

        let mut binding = current_settings
            .bindings
            .get(id)
            .cloned()
            .unwrap_or_else(|| default_binding.clone());

        if binding.current_binding.trim().is_empty() {
            continue;
        }

        // Validate the shortcut for the target implementation
        if let Err(e) =
            validate_shortcut_for_implementation(&binding.current_binding, implementation)
        {
            info!(
                "Shortcut '{}' ({}) is invalid for {:?}: {}. Resetting to default.",
                id, binding.current_binding, implementation, e
            );

            // Reset to default
            binding.current_binding = default_binding.current_binding.clone();
            reset_updates.push((id.clone(), binding.clone()));
            reset_bindings.push(id.clone());
        }

        // Register with the appropriate implementation
        let result = match implementation {
            KeyboardImplementation::Tauri => tauri_impl::register_shortcut(app, binding),
            KeyboardImplementation::PhonaraKeys => phonara_keys::register_shortcut(app, binding),
        };

        if let Err(e) = result {
            error!(
                "Failed to register shortcut '{}' for {:?}: {}",
                id, implementation, e
            );
        }
    }

    // Save settings if any bindings were reset
    if !reset_updates.is_empty() {
        settings::update_settings(app, |current_settings| {
            for (id, binding) in reset_updates {
                current_settings.bindings.insert(id, binding);
            }
        });
    }

    reset_bindings
}

/// Initialize PhonaraKeys if not already initialized, with rollback on failure
fn initialize_phonara_keys_with_rollback(app: &AppHandle) -> Result<bool, String> {
    if app.try_state::<phonara_keys::PhonaraKeysState>().is_some() {
        return Ok(false); // Already initialized, caller should continue
    }

    if let Err(e) = phonara_keys::init_shortcuts(app) {
        error!("Failed to initialize PhonaraKeys: {}", e);
        // Rollback to Tauri
        settings::update_settings(app, |settings| {
            settings.keyboard_implementation = KeyboardImplementation::Tauri;
        });
        crate::secure_input::reconcile_fallback(app);
        tauri_impl::init_shortcuts(app);
        return Err(format!(
            "Failed to initialize PhonaraKeys: {}. Reverted to Tauri.",
            e
        ));
    }

    // init_shortcuts already registered shortcuts
    Ok(true)
}

// ============================================================================
// General Settings Commands
// ============================================================================

#[tauri::command]
#[specta::specta]
pub fn change_shortcut_activation_setting(
    app: AppHandle,
    activation: ShortcutActivation,
) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.shortcut_activation = activation;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_hold_threshold_ms_setting(app: AppHandle, ms: u64) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.hold_threshold_ms = ms;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_audio_feedback_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.audio_feedback = enabled;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_audio_feedback_volume_setting(app: AppHandle, volume: f32) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.audio_feedback_volume = volume;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_sound_theme_setting(app: AppHandle, theme: String) -> Result<(), String> {
    let parsed = match theme.as_str() {
        "marimba" => SoundTheme::Marimba,
        "pop" => SoundTheme::Pop,
        "custom" => SoundTheme::Custom,
        other => {
            warn!("Invalid sound theme '{}', defaulting to marimba", other);
            SoundTheme::Marimba
        }
    };
    settings::update_settings(&app, |settings| {
        settings.sound_theme = parsed;
    });
    Ok(())
}

/// Applies the appearance setting to the native window chrome (title bar), which
/// CSS `data-theme` cannot reach. `System` clears the override so the window
/// follows the OS. Call this on startup and whenever the setting changes to keep
/// the title bar in sync with the in-app palette.
///
/// On Windows this themes the title bar only. On macOS `set_theme` sets
/// `NSApp.appearance` app-wide, which is what we want here: it darkens the title
/// bar and keeps the overlay in step. Linux is left to `data-theme` alone, since
/// its window theming is backend-dependent and unreliable.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn apply_window_theme(app: &AppHandle, theme: ThemeMode) {
    let window_theme = match theme {
        ThemeMode::System => None,
        ThemeMode::Light => Some(tauri::Theme::Light),
        ThemeMode::Dark => Some(tauri::Theme::Dark),
    };
    if let Some(window) = app.get_webview_window("main") {
        if let Err(e) = window.set_theme(window_theme) {
            warn!("Failed to apply window theme: {}", e);
        }
    }
}

#[tauri::command]
#[specta::specta]
pub fn change_translate_to_english_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.translate_to_english = enabled;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_selected_language_setting(app: AppHandle, language: String) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.selected_language = language;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_overlay_position_setting(app: AppHandle, position: String) -> Result<(), String> {
    let parsed = match position.as_str() {
        // "none" is retired (visibility is overlay_style now); fold legacy callers
        // onto Bottom rather than warn.
        "none" | "bottom" => OverlayPosition::Bottom,
        "top" => OverlayPosition::Top,
        other => {
            warn!("Invalid overlay position '{}', defaulting to bottom", other);
            OverlayPosition::Bottom
        }
    };
    settings::update_settings(&app, |settings| {
        settings.overlay_position = parsed;
    });

    // Whether the overlay shows at all is owned by overlay_style now; position
    // only ever toggles Top/Bottom, so the enabled cache is untouched here.
    // Update overlay position without recreating window
    crate::utils::update_overlay_position(&app);

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_overlay_style_setting(app: AppHandle, style: String) -> Result<(), String> {
    let parsed = match style.as_str() {
        "none" => OverlayStyle::None,
        "minimal" => OverlayStyle::Minimal,
        "live" => OverlayStyle::Live,
        other => {
            warn!("Invalid overlay style '{}', defaulting to minimal", other);
            OverlayStyle::Minimal
        }
    };
    settings::update_settings(&app, |settings| {
        settings.overlay_style = parsed;
    });

    // Keep the cached overlay-enabled flag in sync so emit_levels stops (or
    // resumes) emitting on the next audio callback.
    crate::overlay::update_overlay_enabled_cache(parsed != OverlayStyle::None);

    // Reposition in case the window needs to re-center for the new style.
    crate::utils::update_overlay_position(&app);

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_debug_mode_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.debug_mode = enabled;
    });

    // Keep webview log streaming in sync: the live log viewer only exists in
    // debug mode, so logs are forwarded to the frontend only while it is on.
    crate::WEBVIEW_LOG_STREAMING.store(enabled, std::sync::atomic::Ordering::Relaxed);

    // Emit event to notify frontend of debug mode change
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "debug_mode",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_start_hidden_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.start_hidden = enabled;
    });

    // Notify frontend
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "start_hidden",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_autostart_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.autostart_enabled = enabled;
    });

    // Apply the autostart setting immediately
    crate::autostart::apply_autostart(&app, enabled);

    // Notify frontend
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "autostart_enabled",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_update_checks_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    if settings::update_checks_forced_disabled() {
        return Err(
            "Update checks are disabled by system configuration (PHONARA_DISABLE_UPDATER)".into(),
        );
    }

    settings::update_settings(&app, |settings| {
        settings.update_checks_enabled = enabled;
    });

    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "update_checks_enabled",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_show_whats_new_on_update_setting(
    app: AppHandle,
    enabled: bool,
) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.show_whats_new_on_update = enabled;
    });

    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "show_whats_new_on_update",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_whats_new_last_seen_version_setting(
    app: AppHandle,
    version: String,
) -> Result<(), String> {
    let version = version.trim().to_string();
    settings::update_settings(&app, |settings| {
        settings.whats_new_last_seen_version = version.clone();
    });

    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "whats_new_last_seen_version",
            "value": version
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn update_custom_words(app: AppHandle, words: Vec<String>) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.custom_words = words;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn update_transcription_prompt(app: AppHandle, prompt: Option<String>) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.transcription_prompt = prompt;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn get_system_accent_color() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        let output = Command::new("reg")
            .args([
                "query",
                "HKCU\\SOFTWARE\\Microsoft\\Windows\\DWM",
                "/v",
                "AccentColor",
            ])
            .output()
            .ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if line.contains("AccentColor") {
                let hex = line.split_whitespace().last()?;
                let val = u32::from_str_radix(hex.trim_start_matches("0x"), 16).ok()?;
                let a = (val >> 24) & 0xFF;
                let b = (val >> 16) & 0xFF;
                let g = (val >> 8) & 0xFF;
                let r = val & 0xFF;
                return Some(format!("#{:02x}{:02x}{:02x}{:02x}", r, g, b, a));
            }
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

#[tauri::command]
#[specta::specta]
pub fn change_word_correction_threshold_setting(
    app: AppHandle,
    threshold: f64,
) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.word_correction_threshold = threshold;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_extra_recording_buffer_setting(app: AppHandle, ms: u64) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.extra_recording_buffer_ms = ms;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_paste_delay_ms_setting(app: AppHandle, ms: u64) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.paste_delay_ms = ms;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_paste_delay_after_ms_setting(app: AppHandle, ms: u64) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.paste_delay_after_ms = ms;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_reliable_paste_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    let mut settings = settings::get_settings(&app);
    settings.reliable_paste = enabled;
    settings::write_settings(&app, settings);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_paste_method_setting(app: AppHandle, method: String) -> Result<(), String> {
    let parsed = match method.as_str() {
        "ctrl_v" => PasteMethod::CtrlV,
        "direct" => PasteMethod::Direct,
        "none" => PasteMethod::None,
        "shift_insert" => PasteMethod::ShiftInsert,
        "ctrl_shift_v" => PasteMethod::CtrlShiftV,
        "external_script" => PasteMethod::ExternalScript,
        other => {
            warn!("Invalid paste method '{}', defaulting to ctrl_v", other);
            PasteMethod::CtrlV
        }
    };
    settings::update_settings(&app, |settings| {
        settings.paste_method = parsed;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn get_available_typing_tools() -> Vec<String> {
    #[cfg(target_os = "linux")]
    {
        crate::clipboard::get_available_typing_tools()
    }
    #[cfg(not(target_os = "linux"))]
    {
        vec!["auto".to_string()]
    }
}

#[tauri::command]
#[specta::specta]
pub fn change_typing_tool_setting(app: AppHandle, tool: String) -> Result<(), String> {
    let parsed = match tool.as_str() {
        "auto" => TypingTool::Auto,
        "wtype" => TypingTool::Wtype,
        "kwtype" => TypingTool::Kwtype,
        "dotool" => TypingTool::Dotool,
        "ydotool" => TypingTool::Ydotool,
        "xdotool" => TypingTool::Xdotool,
        other => {
            warn!("Invalid typing tool '{}', defaulting to auto", other);
            TypingTool::Auto
        }
    };
    settings::update_settings(&app, |settings| {
        settings.typing_tool = parsed;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_external_script_path_setting(
    app: AppHandle,
    path: Option<String>,
) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.external_script_path = path;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_clipboard_handling_setting(app: AppHandle, handling: String) -> Result<(), String> {
    let parsed = match handling.as_str() {
        "dont_modify" => ClipboardHandling::DontModify,
        "copy_to_clipboard" => ClipboardHandling::CopyToClipboard,
        other => {
            warn!(
                "Invalid clipboard handling '{}', defaulting to dont_modify",
                other
            );
            ClipboardHandling::DontModify
        }
    };
    settings::update_settings(&app, |settings| {
        settings.clipboard_handling = parsed;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_auto_submit_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.auto_submit = enabled;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_auto_submit_key_setting(app: AppHandle, key: String) -> Result<(), String> {
    let parsed = match key.as_str() {
        "enter" => AutoSubmitKey::Enter,
        "ctrl_enter" => AutoSubmitKey::CtrlEnter,
        "cmd_enter" => AutoSubmitKey::CmdEnter,
        other => {
            warn!("Invalid auto submit key '{}', defaulting to enter", other);
            AutoSubmitKey::Enter
        }
    };
    settings::update_settings(&app, |settings| {
        settings.auto_submit_key = parsed;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_post_process_enabled_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    if enabled {
        // Its keys may have been given to another action while it was off.
        let settings = settings::get_settings(&app);
        let id = "transcribe_with_post_process";
        let taken = settings
            .bindings
            .get(id)
            .and_then(|binding| conflicting_binding(&settings, id, &binding.current_binding));
        if let Some(other) = taken {
            warn!("Post-processing not enabled: its shortcut is used by '{other}'");
            return Err(SHORTCUT_IN_USE_ERROR.to_string());
        }
    }

    let binding = settings::update_settings(&app, |settings| {
        settings.post_process_enabled = enabled;
        settings
            .bindings
            .get("transcribe_with_post_process")
            .cloned()
    });

    // Register or unregister the post-processing shortcut
    if let Some(binding) = binding {
        if enabled {
            let _ = register_shortcut(&app, binding);
        } else {
            let _ = unregister_shortcut(&app, binding);
        }
    }

    crate::secure_input::reconcile_fallback(&app);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_experimental_enabled_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.experimental_enabled = enabled;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_post_process_base_url_setting(
    app: AppHandle,
    provider_id: String,
    base_url: String,
) -> Result<(), String> {
    settings::try_update_settings(&app, |settings| {
        let label = settings
            .post_process_provider(&provider_id)
            .map(|provider| provider.label.clone())
            .ok_or_else(|| format!("Provider '{}' not found", provider_id))?;

        let provider = settings
            .post_process_provider_mut(&provider_id)
            .expect("Provider looked up above must exist");

        if provider.id != "custom" {
            return Err(format!(
                "Provider '{}' does not allow editing the base URL",
                label
            ));
        }

        provider.base_url = base_url;
        Ok(())
    })
}

/// Generic helper to validate provider exists
fn validate_provider_exists(
    settings: &settings::AppSettings,
    provider_id: &str,
) -> Result<(), String> {
    if !settings
        .post_process_providers
        .iter()
        .any(|provider| provider.id == provider_id)
    {
        return Err(format!("Provider '{}' not found", provider_id));
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_post_process_api_key_setting(
    app: AppHandle,
    provider_id: String,
    api_key: String,
) -> Result<(), String> {
    settings::try_update_settings(&app, |settings| {
        validate_provider_exists(settings, &provider_id)?;
        settings.post_process_api_keys.insert(provider_id, api_key);
        Ok(())
    })
}

#[tauri::command]
#[specta::specta]
pub fn change_post_process_model_setting(
    app: AppHandle,
    provider_id: String,
    model: String,
) -> Result<(), String> {
    settings::try_update_settings(&app, |settings| {
        validate_provider_exists(settings, &provider_id)?;
        settings.post_process_models.insert(provider_id, model);
        Ok(())
    })
}

#[tauri::command]
#[specta::specta]
pub fn set_post_process_provider(app: AppHandle, provider_id: String) -> Result<(), String> {
    settings::try_update_settings(&app, |settings| {
        validate_provider_exists(settings, &provider_id)?;
        settings.post_process_provider_id = provider_id;
        Ok(())
    })
}

#[tauri::command]
#[specta::specta]
pub fn add_post_process_prompt(
    app: AppHandle,
    name: String,
    prompt: String,
) -> Result<LLMPrompt, String> {
    let new_prompt = settings::update_settings(&app, |settings| {
        // Generate unique ID using timestamp and random component
        let id = format!("prompt_{}", chrono::Utc::now().timestamp_millis());

        let new_prompt = LLMPrompt {
            id: id.clone(),
            name,
            prompt,
        };

        settings.post_process_prompts.push(new_prompt.clone());
        new_prompt
    });

    Ok(new_prompt)
}

#[tauri::command]
#[specta::specta]
pub fn update_post_process_prompt(
    app: AppHandle,
    id: String,
    name: String,
    prompt: String,
) -> Result<(), String> {
    settings::try_update_settings(&app, |settings| {
        if let Some(existing_prompt) = settings
            .post_process_prompts
            .iter_mut()
            .find(|p| p.id == id)
        {
            existing_prompt.name = name;
            existing_prompt.prompt = prompt;
            Ok(())
        } else {
            Err(format!("Prompt with id '{}' not found", id))
        }
    })
}

#[tauri::command]
#[specta::specta]
pub fn delete_post_process_prompt(app: AppHandle, id: String) -> Result<(), String> {
    settings::try_update_settings(&app, |settings| {
        // Don't allow deleting the last prompt
        if settings.post_process_prompts.len() <= 1 {
            return Err("Cannot delete the last prompt".to_string());
        }

        // Find and remove the prompt
        let original_len = settings.post_process_prompts.len();
        settings.post_process_prompts.retain(|p| p.id != id);

        if settings.post_process_prompts.len() == original_len {
            return Err(format!("Prompt with id '{}' not found", id));
        }

        // If the deleted prompt was selected, select the first one or None
        if settings.post_process_selected_prompt_id.as_ref() == Some(&id) {
            settings.post_process_selected_prompt_id =
                settings.post_process_prompts.first().map(|p| p.id.clone());
        }

        Ok(())
    })
}

#[tauri::command]
#[specta::specta]
pub async fn fetch_post_process_models(
    app: AppHandle,
    provider_id: String,
) -> Result<Vec<String>, String> {
    let settings = settings::get_settings(&app);

    // Find the provider
    let provider = settings
        .post_process_providers
        .iter()
        .find(|p| p.id == provider_id)
        .ok_or_else(|| format!("Provider '{}' not found", provider_id))?;

    if provider.id == APPLE_INTELLIGENCE_PROVIDER_ID {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            return Ok(vec![APPLE_INTELLIGENCE_DEFAULT_MODEL_ID.to_string()]);
        }

        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        {
            return Err("Apple Intelligence is only available on Apple silicon Macs running macOS 15 or later.".to_string());
        }
    }

    if is_cli_post_process_provider(&provider.id) {
        return Err(format!(
            "{} does not expose model discovery; enter an optional model identifier manually.",
            provider.label
        ));
    }

    // Get API key
    let api_key = settings
        .post_process_api_keys
        .get(&provider_id)
        .cloned()
        .unwrap_or_default();

    // Skip fetching if no API key for providers that typically need one
    if api_key.trim().is_empty() && provider.requires_api_key {
        return Err(format!(
            "API key is required for {}. Please add an API key to list available models.",
            provider.label
        ));
    }

    crate::llm_client::fetch_models(provider, api_key).await
}

#[tauri::command]
#[specta::specta]
pub fn set_post_process_selected_prompt(app: AppHandle, id: String) -> Result<(), String> {
    settings::try_update_settings(&app, |settings| {
        // Verify the prompt exists
        if !settings.post_process_prompts.iter().any(|p| p.id == id) {
            return Err(format!("Prompt with id '{}' not found", id));
        }

        settings.post_process_selected_prompt_id = Some(id);
        Ok(())
    })
}

#[tauri::command]
#[specta::specta]
pub fn change_mute_while_recording_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.mute_while_recording = enabled;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_append_trailing_space_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.append_trailing_space = enabled;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_lazy_stream_close_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.lazy_stream_close = enabled;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_vad_enabled_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.vad_enabled = enabled;
    });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn change_vad_backend_setting(app: AppHandle, backend: VadBackend) -> Result<(), String> {
    if settings::get_settings(&app).vad_backend == backend {
        return Ok(());
    }

    // Construct/swap the detector and, when necessary, reopen cpal away from
    // the webview thread. Persist only after the runtime change succeeds so a
    // rejected in-progress switch or failed microphone reopen rolls back cleanly.
    let manager = app
        .state::<std::sync::Arc<crate::managers::audio::AudioRecordingManager>>()
        .inner()
        .clone();
    tokio::task::spawn_blocking(move || manager.update_vad_backend(backend))
        .await
        .map_err(|e| format!("audio task join failed: {e}"))?
        .map_err(|e| format!("Failed to update VAD backend: {e}"))?;

    let mut current_settings = settings::get_settings(&app);
    current_settings.vad_backend = backend;
    settings::write_settings(&app, current_settings);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_filler_word_removal_enabled_setting(
    app: AppHandle,
    enabled: bool,
) -> Result<(), String> {
    let mut settings = settings::get_settings(&app);
    settings.filler_word_removal_enabled = enabled;
    settings::write_settings(&app, settings);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_app_language_setting(app: AppHandle, language: String) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.app_language = language.clone();
    });

    // Refresh the tray menu with the new language
    tray::update_tray_menu(&app);

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_show_tray_icon_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |settings| {
        settings.show_tray_icon = enabled;
    });

    // Apply change immediately
    tray::set_tray_visibility(&app, enabled);

    Ok(())
}

/// Persist an accelerator mutation transactionally and make the next model use
/// reload with it. The currently running transcription keeps its engine.
fn update_accelerator_and_reload_next_use(
    app: &AppHandle,
    update: impl FnOnce(&mut settings::AppSettings) -> Result<(), String>,
) -> Result<(), String> {
    settings::try_update_settings(app, update)?;
    let tm = app.state::<std::sync::Arc<crate::managers::transcription::TranscriptionManager>>();
    tm.reload_model_on_next_use();
    Ok(())
}

fn apply_transcribe_acceleration_settings(
    settings: &mut settings::AppSettings,
    accelerator: settings::TranscribeAcceleratorSetting,
    device: Option<String>,
) -> Result<(), String> {
    let normalized_device = match accelerator {
        settings::TranscribeAcceleratorSetting::Auto
        | settings::TranscribeAcceleratorSetting::Cpu => None,
        settings::TranscribeAcceleratorSetting::Gpu => match device {
            Some(device) if !device.trim().is_empty() => Some(device),
            _ => {
                return Err("A GPU accelerator requires a device identifier".to_string());
            }
        },
    };

    settings.transcribe_accelerator = accelerator;
    settings.transcribe_gpu_device = normalized_device;
    settings.whisper_use_gpu = accelerator != settings::TranscribeAcceleratorSetting::Cpu;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_transcribe_acceleration_setting(
    app: AppHandle,
    accelerator: settings::TranscribeAcceleratorSetting,
    device: Option<String>,
) -> Result<(), String> {
    update_accelerator_and_reload_next_use(&app, |current| {
        apply_transcribe_acceleration_settings(current, accelerator, device)
    })
}

#[tauri::command]
#[specta::specta]
pub fn change_transcribe_accelerator_setting(
    app: AppHandle,
    accelerator: settings::TranscribeAcceleratorSetting,
) -> Result<(), String> {
    update_accelerator_and_reload_next_use(&app, |current| {
        current.transcribe_accelerator = accelerator;
        current.whisper_use_gpu = accelerator != settings::TranscribeAcceleratorSetting::Cpu;
        Ok(())
    })
}

#[tauri::command]
#[specta::specta]
pub fn change_ort_accelerator_setting(
    app: AppHandle,
    accelerator: settings::OrtAcceleratorSetting,
) -> Result<(), String> {
    update_accelerator_and_reload_next_use(&app, |current| {
        current.ort_accelerator = accelerator;
        Ok(())
    })
}

#[tauri::command]
#[specta::specta]
pub fn change_transcribe_gpu_device(app: AppHandle, device: Option<String>) -> Result<(), String> {
    update_accelerator_and_reload_next_use(&app, |current| {
        current.transcribe_gpu_device = device;
        Ok(())
    })
}

/// Return which accelerators and GPU devices are available for this build.
///
/// First-call cost is dominated by enumerating GPU devices through the
/// transcribe.cpp Metal/Vulkan backend, which loads dynamic libraries and
/// probes hardware. Run it on the blocking pool so the webview thread
/// stays responsive — see also the startup pre-warm in `lib.rs`.
#[tauri::command]
#[specta::specta]
pub async fn get_available_accelerators() -> crate::managers::transcription::AvailableAccelerators {
    tauri::async_runtime::spawn_blocking(crate::managers::transcription::get_available_accelerators)
        .await
        .expect("get_available_accelerators panicked")
}

#[cfg(test)]
mod shortcut_key_tests {
    use handy_keys::Hotkey;
    use tauri_plugin_global_shortcut::Shortcut;

    #[test]
    fn compound_shortcut_keys_parse_on_both_backends() {
        for key in ["scrolllock", "capslock", "numlock", "pageup", "pagedown"] {
            assert!(
                key.parse::<Shortcut>().is_ok(),
                "global shortcut backend should parse '{key}'"
            );
            assert!(
                key.parse::<Hotkey>().is_ok(),
                "handy-keys backend should parse '{key}'"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_transcribe_acceleration_settings, conflicting_binding, reconcile_registration,
    };
    use crate::settings::{
        get_default_settings, KeyboardImplementation, TranscribeAcceleratorSetting,
    };

    #[test]
    fn a_shortcut_used_by_another_action_is_a_conflict() {
        let mut settings = get_default_settings();
        settings.post_process_enabled = false;
        for implementation in [
            KeyboardImplementation::Tauri,
            KeyboardImplementation::PhonaraKeys,
        ] {
            settings.keyboard_implementation = implementation;
            settings
                .bindings
                .get_mut("show_history")
                .unwrap()
                .current_binding = "ctrl+shift+h".to_string();

            // Spelling and order do not make a different shortcut.
            assert_eq!(
                conflicting_binding(&settings, "transcribe", "shift+ctrl+h").as_deref(),
                Some("show_history")
            );
            assert_eq!(
                conflicting_binding(&settings, "show_history", "ctrl+shift+h"),
                None
            );
            assert_eq!(
                conflicting_binding(&settings, "transcribe", "ctrl+shift+j"),
                None
            );
        }
    }

    #[test]
    fn the_post_processing_shortcut_only_conflicts_while_it_is_enabled() {
        let mut settings = get_default_settings();
        let shortcut = settings.bindings["transcribe_with_post_process"]
            .current_binding
            .clone();
        settings.post_process_enabled = false;
        assert_eq!(
            conflicting_binding(&settings, "transcribe", &shortcut),
            None
        );
        settings.post_process_enabled = true;
        assert_eq!(
            conflicting_binding(&settings, "transcribe", &shortcut).as_deref(),
            Some("transcribe_with_post_process")
        );
    }

    #[test]
    fn late_start_task_cannot_register_after_the_latest_stop_request() {
        let mut registered = None;
        let requested = std::sync::atomic::AtomicBool::new(false);
        requested.store(true, std::sync::atomic::Ordering::SeqCst);
        requested.store(false, std::sync::atomic::Ordering::SeqCst);
        for _ in 0..2 {
            let desired = requested
                .load(std::sync::atomic::Ordering::SeqCst)
                .then_some("escape");
            reconcile_registration(
                &mut registered,
                desired,
                |_| panic!("nothing registered"),
                |_| panic!("recording already stopped"),
            )
            .unwrap();
        }
        assert_eq!(registered, None);
    }

    #[test]
    fn cancel_reconcile_removes_the_original_backend_and_binding() {
        let mut registered = Some(("phonara_keys", "escape"));
        let mut removed = Vec::new();
        let mut added = Vec::new();
        reconcile_registration(
            &mut registered,
            Some(("tauri", "ctrl+escape")),
            |key| {
                removed.push(*key);
                Ok(())
            },
            |key| {
                added.push(*key);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(removed, [("phonara_keys", "escape")]);
        assert_eq!(added, [("tauri", "ctrl+escape")]);
        reconcile_registration(
            &mut registered,
            None,
            |key| {
                removed.push(*key);
                Ok(())
            },
            |_| panic!("stop must not register"),
        )
        .unwrap();
        assert_eq!(removed[1], ("tauri", "ctrl+escape"));
        assert_eq!(registered, None);
    }

    #[test]
    fn failed_cancel_unregister_keeps_the_previous_identity_for_retry() {
        let mut registered = Some("escape");
        let result = reconcile_registration(
            &mut registered,
            None,
            |_| Err("backend unavailable".into()),
            |_| Ok(()),
        );
        assert!(result.is_err());
        assert_eq!(registered, Some("escape"));
        reconcile_registration(&mut registered, None, |_| Ok(()), |_| Ok(())).unwrap();
        assert_eq!(registered, None);
    }

    #[test]
    fn failed_cancel_replacement_restores_the_previous_working_shortcut() {
        let mut registered = Some("escape");
        let mut removed = Vec::new();
        let mut attempted = Vec::new();
        let result = reconcile_registration(
            &mut registered,
            Some("ctrl+escape"),
            |key| {
                removed.push(*key);
                Ok(())
            },
            |key| {
                attempted.push(*key);
                if *key == "ctrl+escape" {
                    Err("shortcut already registered by another application".into())
                } else {
                    Ok(())
                }
            },
        );
        assert_eq!(removed, ["escape"]);
        assert_eq!(attempted, ["ctrl+escape", "escape"]);
        assert_eq!(registered, Some("escape"));
        assert_eq!(
            result.unwrap_err(),
            "shortcut already registered by another application"
        );
    }

    #[test]
    fn failed_cancel_rollback_does_not_claim_the_old_shortcut_is_registered() {
        let mut registered = Some("escape");
        let result = reconcile_registration(
            &mut registered,
            Some("ctrl+escape"),
            |_| Ok(()),
            |_| Err("backend unavailable".into()),
        );
        assert_eq!(registered, None);
        assert!(result
            .unwrap_err()
            .contains("restoring the previous cancel shortcut also failed"));
    }

    #[test]
    fn transcribe_acceleration_normalizes_non_gpu_devices() {
        for accelerator in [
            TranscribeAcceleratorSetting::Auto,
            TranscribeAcceleratorSetting::Cpu,
        ] {
            let mut settings = get_default_settings();
            apply_transcribe_acceleration_settings(
                &mut settings,
                accelerator,
                Some("gpu-7".into()),
            )
            .unwrap();

            assert_eq!(settings.transcribe_accelerator, accelerator);
            assert_eq!(settings.transcribe_gpu_device, None);
            assert_eq!(
                settings.whisper_use_gpu,
                accelerator != TranscribeAcceleratorSetting::Cpu
            );
        }
    }

    #[test]
    fn transcribe_acceleration_requires_a_valid_gpu_device() {
        let mut settings = get_default_settings();
        let original = (
            settings.transcribe_accelerator,
            settings.transcribe_gpu_device.clone(),
            settings.whisper_use_gpu,
        );

        let error = apply_transcribe_acceleration_settings(
            &mut settings,
            TranscribeAcceleratorSetting::Gpu,
            None,
        )
        .unwrap_err();

        assert!(error.contains("device identifier"));
        assert_eq!(
            (
                settings.transcribe_accelerator,
                settings.transcribe_gpu_device,
                settings.whisper_use_gpu,
            ),
            original
        );
    }

    #[test]
    fn transcribe_acceleration_keeps_an_explicit_gpu_device() {
        let mut settings = get_default_settings();
        apply_transcribe_acceleration_settings(
            &mut settings,
            TranscribeAcceleratorSetting::Gpu,
            Some("gpu-3".into()),
        )
        .unwrap();

        assert_eq!(
            settings.transcribe_accelerator,
            TranscribeAcceleratorSetting::Gpu
        );
        assert_eq!(settings.transcribe_gpu_device.as_deref(), Some("gpu-3"));
        assert!(settings.whisper_use_gpu);
    }
}
